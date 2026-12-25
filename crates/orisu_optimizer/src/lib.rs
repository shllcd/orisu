// Portions ported from Tailwind CSS (https://github.com/tailwindlabs/tailwindcss),
// MIT License, Copyright (c) Tailwind Labs, Inc.

use indexmap::IndexSet;
use orisu_allocator::{AllocExt, Allocator, ArenaString, CloneIn};
use orisu_ast::{Builder, Ctx, Node, Nodes, Source, children_at_mut, node_at};
use orisu_parser::segment::segment;
use orisu_parser::selector::{self as sp, SNode};
use orisu_parser::value::extract_used_variables;
use orisu_parser::value::{self as vp, ValueNode};
use orisu_theme::{Theme, UsedVars, opts};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

pub mod polyfills {
    pub const NONE: u8 = 0;
    pub const AT_PROPERTY: u8 = 1 << 0;
    pub const COLOR_MIX: u8 = 1 << 1;
    pub const ALL: u8 = AT_PROPERTY | COLOR_MIX;
}

/// A path from the root of the tree, as deep as the nesting of real stylesheets.
type Path = smallvec::SmallVec<[usize; 4]>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Root {
    Main,
    AtRoots,
    Temp,
}

struct Entry<'a> {
    root: Root,
    path: Path,
    span: usize,
    property: &'a str,
    value: &'a str,
}

struct KeyframeEntry<'a> {
    root: Root,
    path: Path,
    params: &'a str,
}

#[derive(Clone, Copy, Default)]
struct OCtx {
    theme: bool,
    keyframes: bool,
    supports_color_mix: bool,
}

/// The children of `at` are replaced by `nodes` while optimizing.
pub struct Splice<'r, 'a> {
    pub at: &'r Node<'a>,
    pub nodes: SpliceNodes<'r, 'a>,
}

pub enum SpliceNodes<'r, 'a> {
    Nodes(&'r [&'r Node<'a>]),
    Fragments(&'r [Option<Fragment<'a>>]),
}

static FRAGMENTS: &str = "orisu:fragments";

/// Where a splice sits, when its nodes can be optimized one by one ahead of time.
pub struct SpliceContext<'a> {
    ctx: OCtx,
    depth: usize,
    wrappers: Vec<(&'a str, &'a str)>,
}

/// One spliced node, transformed and nested on its own.
pub struct Fragment<'a> {
    is_empty: bool,
    nested: Nodes<'a>,
    /// The containers of `nested` whose declarations get deduplicated.
    dedupe: Vec<Path>,
    keyframes: Vec<&'a str>,
    at_roots: Nodes<'a>,
}

/// What a render needs to know about a declaration's value, worked out once per value instead of once per render.
pub struct ValueCache<'c> {
    alloc: &'c Allocator,
    index: FxHashMap<&'c str, u32>,
    values: Vec<Value<'c>>,
}

struct Value<'c> {
    /// The custom properties the value references.
    vars: &'c [&'c str],
    /// The plain fallback of a `color-mix(…)` value, `None` when the value has none.
    fallback: Option<&'c str>,
}

impl<'c> ValueCache<'c> {
    pub fn new(alloc: &'c Allocator) -> Self {
        Self { alloc, index: FxHashMap::default(), values: Vec::new() }
    }

    /// The properties, the `color-mix(…)` flag and the fallback of `value`, all worked out on the first render that
    /// asks for them.
    fn of<'th>(&mut self, value: &str, theme: &Theme<'th>) -> &mut Value<'c>
    where
        'th: 'c,
    {
        let index = match self.index.get(value) {
            Some(&index) => index,
            None => {
                let alloc = self.alloc;
                let key = alloc.str(value);
                let vars = alloc.alloc_slice_copy(&extract_used_variables(key, alloc));
                let fallback = has_color_mix(key).then(|| color_mix_fallback(key, theme, alloc)).flatten();
                let index = self.values.len() as u32;
                self.values.push(Value { vars, fallback });
                self.index.insert(key, index);
                index
            }
        };
        &mut self.values[index as usize]
    }
}

struct State<'a, 'c: 'a, 't, 'th: 'c> {
    b: Builder<'a>,
    theme: &'t Theme<'th>,
    used: &'t mut UsedVars,
    splice: Option<Splice<'t, 'a>>,
    polyfills: u8,
    at_roots: Nodes<'a>,
    seen_at_properties: FxHashSet<&'a str>,
    theme_vars: Vec<Entry<'a>>,
    keyframes: Vec<KeyframeEntry<'a>>,
    used_keyframes: FxHashSet<&'a str>,
    fallbacks_root: Nodes<'a>,
    fallbacks_universal: Nodes<'a>,
    deps: FxHashMap<&'a str, IndexSet<&'a str, FxBuildHasher>>,
    values: &'t mut ValueCache<'c>,
    /// Where the node being transformed goes, as indices from the root.
    path: Path,
    defer_at_roots: bool,
    fragments: &'t [Option<Fragment<'a>>],
}

/// Compiled once: `memmem` would otherwise prepare the same search for every declaration of a stylesheet.
static COLOR_MIX: std::sync::LazyLock<memchr::memmem::Finder<'static>> =
    std::sync::LazyLock::new(|| memchr::memmem::Finder::new(b"color-mix("));

#[inline]
fn has_color_mix(text: &str) -> bool {
    COLOR_MIX.find(text.as_bytes()).is_some()
}

#[inline]
fn contains_ampersand(selector: &str) -> bool {
    memchr::memchr(b'&', selector.as_bytes()).is_some()
}

fn keyframe_names(value: &str) -> impl Iterator<Item = &str> {
    value.split(|c: char| c.is_whitespace() || c == ',')
}

impl<'a, 'c: 'a, 'th: 'c> State<'a, 'c, '_, 'th> {
    fn transform(&mut self, node: &Node<'a>, parent: &mut Nodes<'a>, root: Root, ctx: OCtx, depth: usize) {
        match node {
            &Node::Decl { property, value, important } => {
                let Some(value) = value else { return };
                if property == "--tw-sort" {
                    return;
                }
                let is_theme_var = ctx.theme && property.starts_with("--");
                if is_theme_var && value == "initial" {
                    return;
                }
                let record = is_theme_var && !ctx.keyframes;
                let theme = self.theme;
                let info = self.values.of(value, theme);
                let (vars, fallback) = (info.vars, info.fallback);
                if !vars.is_empty() {
                    if is_theme_var {
                        for &variable in vars {
                            self.deps.entry(variable).or_default().insert(property);
                        }
                    } else {
                        for &variable in vars {
                            theme.mark_used_variable(variable, self.used);
                        }
                    }
                }
                if property == "animation" {
                    for name in keyframe_names(value) {
                        self.used_keyframes.insert(name);
                    }
                }
                let fallback = fallback.filter(|_| self.polyfills & polyfills::COLOR_MIX != 0 && !ctx.supports_color_mix && !ctx.keyframes);
                let index = parent.len();
                let declaration = Node::Decl { property, value: Some(value), important };
                let span = match fallback {
                    Some(fallback) => {
                        parent.push(Node::Decl { property, value: Some(fallback), important });
                        parent.push(self.b.rule("@supports (color: color-mix(in lab, red, red))", self.b.vec1(declaration)));
                        2
                    }
                    None => {
                        parent.push(declaration);
                        1
                    }
                };
                if record {
                    let mut path = self.path.clone();
                    path.push(index);
                    self.theme_vars.push(Entry { root, path, span, property, value });
                }
            }
            &Node::Rule { selector, ref nodes } => {
                self.path.push(parent.len());
                let mut out = orisu_allocator::Vec::with_capacity_in(nodes.len(), self.b.alloc);
                for child in nodes {
                    self.transform(child, &mut out, root, ctx, depth + 1);
                }
                self.path.pop();
                if !out.is_empty() {
                    parent.push(Node::Rule { selector, nodes: out });
                }
            }
            &Node::AtRule { name, params, ref nodes } if name == "@property" && depth == 0 => {
                if self.seen_at_properties.contains(params) {
                    return;
                }
                if self.polyfills & polyfills::AT_PROPERTY != 0 {
                    let mut initial = None;
                    let mut inherits = false;
                    for prop in nodes {
                        if let Node::Decl { property, value, .. } = prop {
                            if *property == "initial-value" {
                                initial = *value;
                            } else if *property == "inherits" {
                                inherits = *value == Some("true");
                            }
                        }
                    }
                    let fallback = Node::Decl { property: params, value: Some(initial.unwrap_or("initial")), important: false };
                    if inherits {
                        self.fallbacks_root.push(fallback);
                    } else {
                        self.fallbacks_universal.push(fallback);
                    }
                }
                self.seen_at_properties.insert(params);
                self.path.push(parent.len());
                let mut out = self.b.vec();
                for child in nodes {
                    self.transform(child, &mut out, root, ctx, depth + 1);
                }
                self.path.pop();
                parent.push(Node::AtRule { name, params, nodes: out });
            }
            &Node::AtRule { name, params, ref nodes } => {
                let mut ctx = ctx;
                if name == "@keyframes" {
                    ctx.keyframes = true;
                } else if name == "@supports" && has_color_mix(params) {
                    ctx.supports_color_mix = true;
                }
                self.path.push(parent.len());
                let mut out = self.b.vec();
                for child in nodes {
                    self.transform(child, &mut out, root, ctx, depth + 1);
                }
                let path = self.path.clone();
                self.path.pop();
                let keep = !out.is_empty() || matches!(name, "@layer" | "@charset" | "@custom-media" | "@namespace" | "@import" | "@apply");
                if name == "@keyframes" && ctx.theme && keep {
                    self.keyframes.push(KeyframeEntry { root, path, params });
                }
                if keep {
                    parent.push(Node::AtRule { name, params, nodes: out });
                }
            }
            Node::AtRoot(_) if self.defer_at_roots => self.at_roots.push(node.clone_in(self.b.alloc)),
            Node::AtRoot(nodes) => {
                for child in nodes {
                    let start_vars = self.theme_vars.len();
                    let start_kf = self.keyframes.len();
                    let mut temp = self.b.vec();
                    let path = std::mem::take(&mut self.path);
                    self.transform(child, &mut temp, Root::Temp, ctx, 0);
                    self.path = path;
                    let offset = self.at_roots.len();
                    for e in &mut self.theme_vars[start_vars..] {
                        if e.root == Root::Temp {
                            e.root = Root::AtRoots;
                            e.path[0] += offset;
                        }
                    }
                    for e in &mut self.keyframes[start_kf..] {
                        if e.root == Root::Temp {
                            e.root = Root::AtRoots;
                            e.path[0] += offset;
                        }
                    }
                    self.at_roots.extend(temp);
                }
            }
            Node::Context { ctx: node_ctx, nodes } => {
                if node_ctx.is_reference() {
                    return;
                }
                let mut ctx = ctx;
                if let Some(theme) = node_ctx.theme {
                    ctx.theme = theme;
                }
                if let Some(splice) = self.splice.take_if(|splice| std::ptr::eq(splice.at, node)) {
                    match splice.nodes {
                        SpliceNodes::Nodes(nodes) => {
                            for child in nodes {
                                self.transform(child, parent, root, ctx, depth);
                            }
                        }
                        SpliceNodes::Fragments(fragments) => {
                            for fragment in fragments.iter().flatten() {
                                self.used_keyframes.extend(&fragment.keyframes);
                                for at_root in &fragment.at_roots {
                                    self.transform(at_root, parent, root, ctx, depth);
                                }
                            }
                            if fragments.iter().flatten().any(|f| !f.is_empty) {
                                parent.push(Node::Comment(FRAGMENTS));
                            }
                            self.fragments = fragments;
                        }
                    }
                    return;
                }
                if node_ctx.source.is_some() {
                    self.path.push(parent.len());
                    let mut out = self.b.vec();
                    for child in nodes {
                        self.transform(child, &mut out, root, ctx, depth);
                    }
                    self.path.pop();
                    if !out.is_empty() {
                        parent.push(Node::Context { ctx: Ctx { source: node_ctx.source, ..Ctx::default() }, nodes: out });
                    }
                    return;
                }
                for child in nodes {
                    self.transform(child, parent, root, ctx, depth);
                }
            }
            &Node::Comment(c) => parent.push(Node::Comment(c)),
        }
    }

    fn is_variable_used(&self, variable: &'a str, seen: &mut FxHashSet<&'a str>) -> bool {
        if !seen.insert(variable) {
            return true;
        }
        if self.theme.get_options(variable, self.used) & (opts::STATIC | opts::USED) != 0 {
            return true;
        }
        if let Some(deps) = self.deps.get(variable) {
            for dep in deps {
                if self.is_variable_used(dep, seen) {
                    return true;
                }
            }
        }
        false
    }
}

pub fn optimize_ast<'a, 'th: 'a>(
    ast: &[Node<'a>],
    theme: &Theme<'th>,
    used: &mut UsedVars,
    polyfill_flags: u8,
    alloc: &'a Allocator,
) -> Nodes<'a> {
    optimize_spliced(ast, None, theme, used, polyfill_flags, alloc, &mut ValueCache::new(alloc))
}

pub fn optimize_spliced<'a, 'c: 'a, 'th: 'c>(
    ast: &[Node<'a>],
    splice: Option<Splice<'_, 'a>>,
    theme: &Theme<'th>,
    used: &mut UsedVars,
    polyfill_flags: u8,
    alloc: &'a Allocator,
    values: &mut ValueCache<'c>,
) -> Nodes<'a> {
    let b = Builder::new(alloc);
    let mut st = State {
        b,
        theme,
        used,
        splice,
        polyfills: polyfill_flags,
        at_roots: b.vec(),
        seen_at_properties: FxHashSet::default(),
        theme_vars: Vec::new(),
        keyframes: Vec::new(),
        used_keyframes: FxHashSet::default(),
        fallbacks_root: b.vec(),
        fallbacks_universal: b.vec(),
        deps: FxHashMap::default(),
        values,
        path: Path::new(),
        defer_at_roots: false,
        fragments: &[],
    };
    let mut new_ast = orisu_allocator::Vec::with_capacity_in(ast.len(), alloc);
    for node in ast {
        st.transform(node, &mut new_ast, Root::Main, OCtx::default(), 0);
    }

    let animate_prefix = theme.prefix_key("--animate-", alloc);
    let mut removals: Vec<(Root, Path, usize)> = Vec::new();
    let theme_vars = std::mem::take(&mut st.theme_vars);
    let mut seen = FxHashSet::default();
    for entry in theme_vars {
        seen.clear();
        if st.is_variable_used(entry.property, &mut seen) {
            if entry.property.starts_with(animate_prefix) {
                for name in keyframe_names(entry.value) {
                    st.used_keyframes.insert(name);
                }
            }
            continue;
        }
        removals.push((entry.root, entry.path, entry.span));
    }
    removals.sort_by(|a, b| b.cmp(a));
    let mut removed: Vec<Path> = Vec::new();
    let mut mask: Vec<bool> = Vec::new();
    let mut at = 0;
    while at < removals.len() {
        let (root, ref path, _) = removals[at];
        let parent_path = path.split_last().map(|(_, p)| Path::from_slice(p)).unwrap_or_else(Path::new);
        let mut end = at;
        while end < removals.len()
            && removals[end].0 == root
            && Path::from_slice(removals[end].1.split_last().map_or(&[], |(_, p)| p)) == parent_path
        {
            end += 1;
        }
        let ranges = &removals[at..end];
        at = end;
        if root == Root::Main && removed.iter().any(|r| path.starts_with(r)) {
            continue;
        }
        let tree = if root == Root::Main { &mut new_ast } else { &mut st.at_roots };
        let Some(container) = children_at_mut(tree, &parent_path) else {
            continue;
        };
        let length = container.len();
        let mut dropped = false;
        for (_, range_path, span) in ranges {
            let index = range_path.last().copied().unwrap_or(0);
            let span = *span;
            if index + span > length {
                continue;
            }
            if mask.is_empty() {
                mask.resize(length, false);
            }
            for drop in &mut mask[index..index + span] {
                *drop = true;
                dropped = true;
            }
        }
        if dropped {
            let mut i = 0;
            container.retain(|_| {
                let keep = !mask[i];
                i += 1;
                keep
            });
            mask.clear();
        }
        if root != Root::Main || !container.is_empty() || parent_path.is_empty() {
            continue;
        }
        if !matches!(node_at(tree, &parent_path), Some(Node::Rule { .. })) {
            continue;
        }
        let mut chain = parent_path;
        while let Some(&last) = chain.last() {
            let holder = &chain[..chain.len() - 1];
            let removable = holder.is_empty() || matches!(node_at(tree, holder), Some(Node::AtRule { .. }));
            if !removable {
                break;
            }
            let Some(container) = children_at_mut(tree, holder) else {
                break;
            };
            if last < container.len() {
                container.remove(last);
            }
            removed.push(chain.clone());
            chain.pop();
        }
    }

    let mut kf_removals: Vec<usize> = st
        .keyframes
        .iter()
        .filter(|k| k.root == Root::AtRoots && k.path.len() == 1 && !st.used_keyframes.contains(k.params))
        .map(|k| k.path[0])
        .collect();
    kf_removals.sort_unstable_by(|a, b| b.cmp(a));
    kf_removals.dedup();
    for i in kf_removals {
        if i < st.at_roots.len() {
            st.at_roots.remove(i);
        }
    }

    new_ast.append(&mut st.at_roots);

    if polyfill_flags & polyfills::AT_PROPERTY != 0 {
        let mut fallback_ast = b.vec();
        if !st.fallbacks_root.is_empty() {
            fallback_ast.push(b.style_rule(":root, :host", std::mem::replace(&mut st.fallbacks_root, b.vec())));
        }
        if !st.fallbacks_universal.is_empty() {
            let nodes = std::mem::replace(&mut st.fallbacks_universal, b.vec());
            fallback_ast.push(b.style_rule("*, ::before, ::after, ::backdrop", nodes));
        }
        if !fallback_ast.is_empty() {
            let first_valid = new_ast
                .iter()
                .position(|n| match n {
                    Node::Comment(_) => false,
                    Node::AtRule { name, .. } => *name != "@charset" && *name != "@import",
                    _ => true,
                })
                .unwrap_or(new_ast.len());
            new_ast.insert(first_valid, b.at_rule("@layer", "properties", b.vec()));
            new_ast.push(b.at_rule(
                "@layer",
                "properties",
                b.vec1(b.at_rule(
                    "@supports",
                    "((-webkit-hyphens: none) and (not (margin-trim: block))) or ((-moz-orient: inline) and (not (color:rgb(from red r g b))))",
                    fallback_ast,
                )),
            ));
        }
    }

    let (mut ast, paths) = nest(new_ast, Vec::new(), st.fragments, alloc);
    dedupe_decls(&mut ast, paths);
    ast
}

/// `None` when the splice at `path` is not directly inside hoistable at-rules, or a later sibling could continue its last rule.
pub fn splice_context<'a>(ast: &[Node<'a>], path: &[usize]) -> Option<SpliceContext<'a>> {
    let mut cx = SpliceContext { ctx: OCtx::default(), depth: 0, wrappers: Vec::new() };
    let mut nodes = ast;
    let mut in_context = false;
    let mut tail_ok = true;
    for &i in path {
        let node = nodes.get(i)?;
        let later_ok = nodes[i + 1..].iter().all(|n| matches!(n, Node::Rule { .. } | Node::AtRule { .. }));
        tail_ok = later_ok && (tail_ok || !in_context);
        match node {
            Node::Context { ctx, nodes: children } => {
                if ctx.is_reference() {
                    return None;
                }
                if let Some(theme) = ctx.theme {
                    cx.ctx.theme = theme;
                }
                in_context = true;
                nodes = children;
            }
            &Node::AtRule { name, params, nodes: ref children } if name != "@scope" && HOISTABLE.contains(&name) => {
                if name == "@supports" && has_color_mix(params) {
                    cx.ctx.supports_color_mix = true;
                }
                cx.wrappers.push((name, params));
                cx.depth += 1;
                in_context = false;
                nodes = children;
            }
            _ => return None,
        }
    }
    (in_context && tail_ok && !cx.wrappers.is_empty() && !cx.ctx.theme).then_some(cx)
}

/// One fragment per node, `None` where the node declares theme variables, which only the whole stylesheet can prune, or
/// becomes something other than rules.
pub fn fragments<'a, 'c: 'a, 'th: 'c, 'n>(
    nodes: impl IntoIterator<Item = &'n Node<'a>>,
    cx: &SpliceContext<'a>,
    theme: &Theme<'th>,
    used: &mut UsedVars,
    polyfill_flags: u8,
    alloc: &'a Allocator,
    values: &mut ValueCache<'c>,
) -> Vec<Option<Fragment<'a>>>
where
    'a: 'n,
{
    let b = Builder::new(alloc);
    let mut st = State {
        b,
        theme,
        used,
        splice: None,
        polyfills: polyfill_flags,
        at_roots: b.vec(),
        seen_at_properties: FxHashSet::default(),
        theme_vars: Vec::new(),
        keyframes: Vec::new(),
        used_keyframes: FxHashSet::default(),
        fallbacks_root: b.vec(),
        fallbacks_universal: b.vec(),
        deps: FxHashMap::default(),
        values,
        path: Path::new(),
        defer_at_roots: true,
        fragments: &[],
    };
    let mut n = Nester::new(b, cx.wrappers.clone(), &[], 0);
    nodes
        .into_iter()
        .map(|node| {
            let mut out = b.vec();
            st.transform(node, &mut out, Root::Main, cx.ctx, cx.depth);
            let at_roots = std::mem::replace(&mut st.at_roots, b.vec());
            let keyframes = st.used_keyframes.drain().collect();
            if !st.theme_vars.is_empty()
                || !st.keyframes.is_empty()
                || out.iter().any(|n| !matches!(n, Node::Rule { .. } | Node::AtRule { .. }))
            {
                st.theme_vars.clear();
                st.keyframes.clear();
                return None;
            }
            let is_empty = out.is_empty();
            for node in out {
                n.visit(node);
            }
            n.cursor = Cursor::None;
            let nested = std::mem::replace(&mut n.result, b.vec());
            let dedupe = n.dedupe.drain(..).collect();
            Some(Fragment { is_empty, nested, dedupe, keyframes, at_roots })
        })
        .collect()
}

fn color_mix_fallback<'a, 'th: 'a>(value: &'a str, theme: &Theme<'th>, alloc: &'a Allocator) -> Option<&'a str> {
    let mut ast = vp::parse_in(value, alloc);
    let mut requires = false;
    polyfill_nodes(&mut ast, theme, &mut requires, alloc);
    requires.then(|| vp::to_css(&ast, alloc))
}

/// Replaces the comments in `css` with a space: the value parser turns the commas inside them into separators.
fn strip_comments<'a>(css: &'a str, alloc: &'a Allocator) -> &'a str {
    let mut out = ArenaString::with_capacity_in(css.len(), alloc);
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => {
                out.push(' ');
                rest = &rest[start + 2 + end + 2..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out.into_bump_str()
}

/// Whether `args` starts with a color interpolation method such as `in oklab,`. Without one the node after
/// the first `,` is the second color, and Lightning CSS does not compute the fallback either.
fn has_interpolation_method(args: &str) -> bool {
    let args = args.trim_start();
    matches!(args.get(..2), Some(prefix) if prefix.eq_ignore_ascii_case("in")) && args[2..].starts_with(char::is_whitespace)
}

/// The color space after `in`, which is not necessarily the third node when there is leading whitespace.
fn colorspace<'a, 'b>(children: &'b mut orisu_allocator::Vec<'a, ValueNode<'a>>) -> Option<&'b mut ValueNode<'a>> {
    let index = children.iter().position(|n| !matches!(n, ValueNode::Separator(_)))? + 2;
    children.get_mut(index)
}

fn polyfill_nodes<'a, 'th: 'a>(
    nodes: &mut orisu_allocator::Vec<'a, ValueNode<'a>>,
    theme: &Theme<'th>,
    requires: &mut bool,
    alloc: &'a Allocator,
) {
    let mut i = 0;
    while i < nodes.len() {
        let mut replacement = None;
        match &mut nodes[i] {
            ValueNode::Function(name, children) if *name == "color-mix" => {
                let raw = vp::to_css(children, alloc);
                let args = if raw.contains("/*") {
                    let stripped = strip_comments(raw, alloc);
                    *children = vp::parse_in(stripped, alloc);
                    stripped
                } else {
                    raw
                };
                if has_interpolation_method(args) {
                    let mut unresolvable = false;
                    let mut current_color = false;
                    inline_vars(children, theme, requires, &mut unresolvable, &mut current_color, alloc);
                    if unresolvable || current_color {
                        if let Some(sep) = children.iter().position(|n| matches!(n, ValueNode::Separator(v) if v.trim().contains(',')))
                            && let Some(first) = children.get(sep + 1)
                        {
                            replacement = Some(first.clone_in(alloc));
                        }
                    } else if *requires
                        && let Some(ValueNode::Word(space)) = colorspace(children)
                        && matches!(*space, "oklab" | "oklch" | "lab" | "lch")
                    {
                        *space = "srgb";
                    }
                }
                if replacement.is_none() {
                    polyfill_nodes(children, theme, requires, alloc);
                }
            }
            ValueNode::Function(_, children) => polyfill_nodes(children, theme, requires, alloc),
            _ => {}
        }
        match replacement {
            Some(node) => nodes[i] = node,
            None => i += 1,
        }
    }
}

fn inline_vars<'a, 'th: 'a>(
    nodes: &mut [ValueNode<'a>],
    theme: &Theme<'th>,
    requires: &mut bool,
    unresolvable: &mut bool,
    current_color: &mut bool,
    alloc: &'a Allocator,
) {
    for node in nodes.iter_mut() {
        if let ValueNode::Word(w) = node
            && w.eq_ignore_ascii_case("currentcolor")
        {
            *current_color = true;
            *requires = true;
            continue;
        }
        let mut replaced = None;
        if let ValueNode::Function(name, children) = node
            && *name == "var"
            && let Some(ValueNode::Word(first)) = children.first()
        {
            let mut seen: FxHashSet<&str> = FxHashSet::default();
            let mut var_name: &'a str = first;
            loop {
                if !seen.insert(var_name) {
                    *unresolvable = true;
                    break;
                }
                *requires = true;
                let Some(inlined) = theme.resolve_value(None, &[var_name]) else {
                    *unresolvable = true;
                    break;
                };
                if inlined.eq_ignore_ascii_case("currentcolor") {
                    *current_color = true;
                    break;
                }
                if inlined.starts_with("var(") {
                    match vp::parse_in(inlined, alloc).into_iter().next() {
                        Some(ValueNode::Function("var", c)) => match c.into_iter().next() {
                            Some(ValueNode::Word(w)) => var_name = w,
                            _ => break,
                        },
                        _ => break,
                    }
                } else {
                    replaced = Some(inlined);
                    break;
                }
            }
        }
        match replaced {
            Some(color) => *node = ValueNode::Word(color),
            None => {
                if let ValueNode::Function(_, children) = node {
                    inline_vars(children, theme, requires, unresolvable, current_color, alloc);
                }
            }
        }
    }
}

const HOISTABLE: &[&str] = &["@container", "@layer", "@media", "@page", "@scope", "@starting-style", "@supports", "@view-transition"];
const DROPPABLE_IF_EMPTY: &[&str] = &["@container", "@media", "@page", "@scope", "@starting-style", "@supports", "@view-transition"];

/// Unknown pseudo-elements such as `::ng-deep` or `::v-deep` may be rewritten by another compiler, so only these are known
/// to end a selector. Functional ones are listed without their arguments.
const STANDARD_PSEUDO_ELEMENTS: &[&str] = &[
    "::after",
    "::backdrop",
    "::before",
    "::checkmark",
    "::column",
    "::cue",
    "::cue-region",
    "::details-content",
    "::file-selector-button",
    "::first-letter",
    "::first-line",
    "::grammar-error",
    "::highlight",
    "::marker",
    "::part",
    "::picker",
    "::picker-icon",
    "::placeholder",
    "::scroll-button",
    "::scroll-marker",
    "::scroll-marker-group",
    "::search-text",
    "::selection",
    "::slotted",
    "::spelling-error",
    "::target-text",
    "::view-transition",
    "::view-transition-group",
    "::view-transition-group-children",
    "::view-transition-image-pair",
    "::view-transition-new",
    "::view-transition-old",
];

fn is_standard_pseudo_element(node: &SNode<'_>) -> bool {
    let (SNode::Selector(value) | SNode::Function(value, _)) = node else {
        return false;
    };
    sp::is_pseudo_element(value)
        && (!value.starts_with("::") || value.starts_with("::-") || STANDARD_PSEUDO_ELEMENTS.iter().any(|p| p.eq_ignore_ascii_case(value)))
}

/// Whether the selector text holds a pseudo-element, the only way any of its parts can never match. A cheaper stand-in for
/// parsing it, since almost no selector has one.
fn has_pseudo_element(selector: &str) -> bool {
    const LEGACY: [&[u8]; 4] = [b":before", b":after", b":first-line", b":first-letter"];
    let bytes = selector.as_bytes();
    let mut from = 0;
    while let Some(at) = memchr::memchr(b':', &bytes[from..]) {
        let rest = &bytes[from + at..];
        if rest.starts_with(b"::") || LEGACY.iter().any(|name| rest.len() >= name.len() && rest[..name.len()].eq_ignore_ascii_case(name)) {
            return true;
        }
        from += at + 1;
    }
    false
}

/// A pseudo-element can only be followed by pseudo-classes, so a selector with a combinator after one matches nothing.
fn can_never_match(ast: &[SNode<'_>]) -> bool {
    !ast.is_empty() && ast.iter().all(is_dead_selector)
}

fn is_dead_selector(node: &SNode<'_>) -> bool {
    match node {
        SNode::List(nodes) => nodes.iter().all(is_dead_selector),
        SNode::Complex(nodes) => nodes.iter().enumerate().any(|(i, child)| match child {
            SNode::Combinator(_) => i > 0 && is_pseudo_element_end(&nodes[i - 1]),
            child => is_dead_selector(child),
        }),
        SNode::Compound(nodes) => nodes.iter().any(is_dead_selector),
        SNode::Function(name, nodes) => matches!(*name, ":is" | ":where") && can_never_match(nodes),
        _ => false,
    }
}

fn is_pseudo_element_end(node: &SNode<'_>) -> bool {
    match node {
        SNode::Compound(nodes) => nodes.iter().any(is_standard_pseudo_element),
        node => is_standard_pseudo_element(node),
    }
}

fn contains_scope(nodes: &[Node<'_>]) -> bool {
    nodes.iter().any(|node| node.is_at_rule("@scope") || node.children().is_some_and(|children| contains_scope(children)))
}

enum Cursor {
    None,
    At(Path),
    Detached,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PKind {
    List,
    Complex,
    Compound,
    Function,
}

fn pkind(node: &SNode<'_>) -> Option<PKind> {
    match node {
        SNode::List(_) => Some(PKind::List),
        SNode::Complex(_) => Some(PKind::Complex),
        SNode::Compound(_) => Some(PKind::Compound),
        SNode::Function(..) => Some(PKind::Function),
        _ => None,
    }
}

struct NestCtx<'a, 'p> {
    last: &'a str,
    wrapped: &'a str,
    parent_ast: &'p [SNode<'a>],
}

impl<'a> NestCtx<'a, '_> {
    fn pa0_complex(&self) -> bool {
        matches!(self.parent_ast.first(), Some(SNode::Complex(_)))
    }

    fn pa0_universal_or_type(&self) -> bool {
        self.parent_ast.first().is_some_and(|n| n.is_universal() || n.is_type())
    }

    fn parent_is_list(&self) -> bool {
        self.parent_ast.len() == 1 && matches!(self.parent_ast[0], SNode::List(_))
    }

    fn replace(
        &self,
        nodes: &mut orisu_allocator::Vec<'a, SNode<'a>>,
        parent: Option<PKind>,
        grand: Option<(PKind, bool)>,
        changed: &mut bool,
    ) {
        let mut i = 0;
        while i < nodes.len() {
            if matches!(&nodes[i], SNode::Selector("&")) {
                *changed = true;
                let value = self.amp_value(nodes, i, parent, grand);
                nodes[i] = SNode::Selector(value);
            } else if let Some(kind) = pkind(&nodes[i]) {
                let grand_info = parent.map(|p| (p, i == 0));
                if let Some(children) = nodes[i].children_mut() {
                    self.replace(children, Some(kind), grand_info, changed);
                }
            }
            if i == 0 && nodes.len() > 1 && parent == Some(PKind::Compound) && nodes[0].is_universal() {
                let keep = matches!(&nodes[1], SNode::Selector(v) if v.starts_with('|'));
                if !keep {
                    nodes.remove(0);
                    continue;
                }
            }
            i += 1;
        }
    }

    fn amp_value(&self, siblings: &[SNode<'a>], index: usize, parent: Option<PKind>, grand: Option<(PKind, bool)>) -> &'a str {
        let Some(parent) = parent else {
            return self.wrapped;
        };
        if self.parent_is_list() {
            return self.wrapped;
        }
        match parent {
            PKind::Complex => {
                if index == 0 || !self.pa0_complex() {
                    self.last
                } else {
                    self.wrapped
                }
            }
            PKind::Compound => {
                if self.pa0_complex()
                    && let Some((PKind::Complex, parent_is_first)) = grand
                    && !parent_is_first
                {
                    return self.wrapped;
                }
                if siblings[index + 1..].iter().any(|s| s.is_universal() || s.is_type()) {
                    return self.wrapped;
                }
                if index == 0 {
                    return self.last;
                }
                if self.pa0_complex() || self.pa0_universal_or_type() {
                    return self.wrapped;
                }
                self.last
            }
            PKind::Function => self.last,
            PKind::List => self.wrapped,
        }
    }
}

struct Nester<'a, 'f> {
    b: Builder<'a>,
    /// Each selector and whether it can never match anything.
    selector_stack: Vec<(&'a str, bool)>,
    source: Option<Source>,
    at_rule_stack: Vec<(&'a str, &'a str)>,
    cursor: Cursor,
    seen_props: FxHashSet<&'a str>,
    dedupe: IndexSet<Path, FxBuildHasher>,
    result: Nodes<'a>,
    parse_cache: FxHashMap<&'a str, orisu_allocator::Vec<'a, SNode<'a>>>,
    /// Where each merged level of a fragment landed, reused across fragments.
    levels: Vec<(usize, bool)>,
    fragments: &'f [Option<Fragment<'a>>],
}

impl<'a, 'f> Nester<'a, 'f> {
    fn new(b: Builder<'a>, at_rule_stack: Vec<(&'a str, &'a str)>, fragments: &'f [Option<Fragment<'a>>], capacity: usize) -> Self {
        Nester {
            b,
            selector_stack: Vec::new(),
            source: None,
            at_rule_stack,
            cursor: Cursor::None,
            seen_props: FxHashSet::default(),
            dedupe: IndexSet::default(),
            result: orisu_allocator::Vec::with_capacity_in(capacity, b.alloc),
            parse_cache: FxHashMap::default(),
            levels: Vec::new(),
            fragments,
        }
    }

    fn splice(&mut self) {
        for fragment in self.fragments.iter().flatten() {
            self.merge(&fragment.nested, &fragment.dedupe);
        }
        self.cursor = Cursor::None;
    }

    /// Appends nodes nested on their own, joining the first of each level with the last node at that level like `emit` does.
    fn merge(&mut self, nodes: &[Node<'a>], dedupe: &[Path]) {
        let alloc = self.b.alloc;
        self.levels.clear();
        let mut path = Path::new();
        let mut nodes = nodes;
        while let Some((first, rest)) = nodes.split_first() {
            let Some(target) = children_at_mut(&mut self.result, &path) else {
                return;
            };
            let len = target.len();
            match (target.last_mut(), first) {
                (Some(Node::AtRule { name: ln, params: lp, .. }), Node::AtRule { name, params, nodes: children })
                    if ln == name && lp == params && !children.is_empty() =>
                {
                    target.extend(rest.iter().map(|n| n.clone_in(alloc)));
                    self.levels.push((len - 1, true));
                    path.push(len - 1);
                    nodes = children;
                }
                (Some(Node::Rule { selector: ls, nodes: existing }), Node::Rule { selector, nodes: children }) if ls == selector => {
                    let before = existing.len();
                    existing.extend(children.iter().map(|n| n.clone_in(alloc)));
                    target.extend(rest.iter().map(|n| n.clone_in(alloc)));
                    self.levels.push((len - 1, true));
                    self.levels.push((before, false));
                    path.push(len - 1);
                    self.dedupe.insert(path);
                    break;
                }
                _ => {
                    target.extend(nodes.iter().map(|n| n.clone_in(alloc)));
                    self.levels.push((len, false));
                    break;
                }
            }
        }
        for fpath in dedupe {
            let mut on_chain = true;
            let mut rpath = Path::with_capacity(fpath.len());
            for (depth, &i) in fpath.iter().enumerate() {
                match self.levels.get(depth) {
                    Some(&(base, merged)) if on_chain => {
                        rpath.push(base + i);
                        on_chain = merged && i == 0;
                    }
                    _ => {
                        on_chain = false;
                        rpath.push(i);
                    }
                }
            }
            self.dedupe.insert(rpath);
        }
    }

    /// Replaces each `&` in `selector` with `last`, or prefixes `selector` with it when there is none.
    fn substitute(&mut self, selector: &'a str, last: &'a str, out: &mut ArenaString<'a>) {
        let alloc = self.b.alloc;
        let parent_ast = self.parse_cache.entry(last).or_insert_with(|| sp::parse_in(last, alloc));
        let last_is_list = parent_ast.len() == 1 && matches!(parent_ast[0], SNode::List(_));
        let wrapped: &'a str = orisu_allocator::afmt!(alloc, ":is({last})");
        if contains_ampersand(selector) {
            let nctx = NestCtx { last, wrapped, parent_ast };
            let mut ast = sp::parse_in(selector, alloc);
            let mut changed = false;
            nctx.replace(&mut ast, None, None, &mut changed);
            if changed {
                sp::write_css(&ast, out, false);
                return;
            }
        }
        out.push_str(if last_is_list { wrapped } else { last });
        out.push(' ');
        out.push_str(selector);
    }

    fn can_never_match(&self, selector: &str) -> bool {
        has_pseudo_element(selector)
            && selector.bytes().any(|b| matches!(b, b' ' | b'>' | b'+' | b'~'))
            && can_never_match(&sp::parse_in(self.b.alloc.str(selector), self.b.alloc))
    }

    fn is_dead(&self) -> bool {
        self.selector_stack.last().is_some_and(|&(_, dead)| dead)
    }

    /// `false` for a nested `&` rule, which only groups its children.
    fn enter_rule(&mut self, selector: &'a str) -> bool {
        let alloc = self.b.alloc;
        if self.selector_stack.is_empty() {
            if contains_ampersand(selector) {
                let scope = if self.at_rule_stack.iter().any(|&(name, _)| name == "@scope") { ":where(:scope)" } else { ":scope" };
                let mut ast = sp::parse_in(selector, alloc);
                let mut changed = false;
                sp::walk_mut(&mut ast, &mut |n| {
                    if matches!(n, SNode::Selector("&")) {
                        changed = true;
                        *n = SNode::Selector(scope);
                    }
                });
                self.selector_stack.push((if changed { sp::to_css(&ast, alloc) } else { selector }, false));
            } else {
                self.selector_stack.push((selector, false));
            }
            return true;
        }
        if selector == "&" {
            return false;
        }
        let last = self.selector_stack.last().map_or("", |&(s, _)| s);
        let mut all = ArenaString::with_capacity_in(selector.len() + last.len() * 2, alloc);
        let mut live = Vec::new();
        let mut any_dead = false;
        for (n, part) in segment(selector, b',').into_iter().enumerate() {
            if n > 0 {
                all.push_str(", ");
            }
            let start = all.len();
            self.substitute(part, last, &mut all);
            if self.can_never_match(&all[start..]) {
                any_dead = true;
            } else {
                live.push(start..all.len());
            }
        }
        let entry = if !any_dead || live.is_empty() {
            (all.into_bump_str(), any_dead)
        } else {
            let mut out = ArenaString::with_capacity_in(all.len(), alloc);
            for (n, range) in live.into_iter().enumerate() {
                if n > 0 {
                    out.push_str(", ");
                }
                out.push_str(&all[range]);
            }
            (out.into_bump_str(), false)
        };
        self.selector_stack.push(entry);
        true
    }

    /// Resolves the `&` in the preludes of an `@scope` rule; `None` when nothing can be in scope. The second value is
    /// whether the scope start took over the parent selector, so the rules inside resolve like top-level rules.
    fn scope_params(&mut self, params: &'a str) -> Option<(&'a str, bool)> {
        let alloc = self.b.alloc;
        let is_variant = self.source == Some(Source::Variant);
        let parent = self.selector_stack.last().map(|&(s, _)| s);
        if !contains_ampersand(params) && (is_variant || parent.is_none()) {
            return Some((params, false));
        }
        let mut ast = vp::parse(params, alloc);
        let mut is_end = false;
        let mut consumed = false;
        let mut start = None;
        for node in ast.iter_mut() {
            let ValueNode::Function(name, children) = node else {
                if matches!(node, ValueNode::Word("to")) {
                    is_end = true;
                }
                continue;
            };
            if !name.is_empty() {
                continue;
            }
            let selector = vp::to_css(children, alloc);
            let mut out = ArenaString::new_in(alloc);
            if !is_end
                && !is_variant
                && let Some(parent) = parent
            {
                for (n, part) in segment(selector, b',').into_iter().enumerate() {
                    if n > 0 {
                        out.push_str(", ");
                    }
                    self.substitute(part.trim(), parent, &mut out);
                }
                consumed = true;
            } else if contains_ampersand(selector) {
                let replacement = if is_end { ":where(:scope)" } else { parent.unwrap_or(":scope") };
                self.substitute(selector, replacement, &mut out);
                consumed |= !is_end && parent.is_some();
            } else {
                if !is_end {
                    start = Some(selector);
                }
                continue;
            }
            let resolved = out.into_bump_str();
            *children = orisu_allocator::Vec::from_iter_in([ValueNode::Word(resolved)], alloc);
            if !is_end {
                start = Some(resolved);
            }
        }
        if consumed
            && let Some(start) = start
            && self.is_dead()
            && self.can_never_match(start)
        {
            return None;
        }
        Some((vp::to_css(&ast, alloc), consumed))
    }

    fn visit(&mut self, node: Node<'a>) {
        match node {
            Node::Rule { selector, nodes } => {
                self.cursor = Cursor::None;
                if !self.enter_rule(selector) {
                    for child in nodes {
                        self.visit(child);
                    }
                    return;
                }
                if !self.is_dead() && nodes.iter().any(|c| matches!(c, Node::Decl { .. })) && !contains_scope(&nodes) {
                    for child in nodes {
                        self.emit(child);
                    }
                } else {
                    for child in nodes {
                        self.visit(child);
                    }
                }
                self.cursor = Cursor::None;
                self.selector_stack.pop();
            }
            Node::AtRule { name, params, mut nodes } => {
                self.cursor = Cursor::None;
                if self.is_dead() {
                    if name == "@layer" && nodes.is_empty() {
                        let dead = std::mem::take(&mut self.selector_stack);
                        self.emit(Node::AtRule { name, params, nodes });
                        self.selector_stack = dead;
                        return;
                    }
                    if nodes.is_empty() || !HOISTABLE.contains(&name) {
                        return;
                    }
                }
                if (nodes.is_empty() && !DROPPABLE_IF_EMPTY.contains(&name)) || !HOISTABLE.contains(&name) {
                    self.emit(Node::AtRule { name, params, nodes });
                    return;
                }
                let mut params = params;
                let mut masked = None;
                if name == "@scope" {
                    self.group_scope_declarations(&mut nodes);
                    let Some((resolved, consumed)) = self.scope_params(params) else {
                        return;
                    };
                    params = resolved;
                    if consumed {
                        masked = Some(std::mem::take(&mut self.selector_stack));
                    }
                }
                self.at_rule_stack.push((name, params));
                for child in nodes {
                    self.visit(child);
                }
                self.cursor = Cursor::None;
                self.at_rule_stack.pop();
                if let Some(stack) = masked {
                    self.selector_stack = stack;
                }
            }
            Node::Comment(c) if std::ptr::eq(c, FRAGMENTS) => self.splice(),
            Node::Decl { .. } | Node::Comment(_) if self.is_dead() => {}
            node @ (Node::Decl { .. } | Node::Comment(_)) => self.emit(node),
            Node::Context { ctx, nodes } => {
                let source = self.source;
                if ctx.source.is_some() {
                    self.source = ctx.source;
                }
                for child in nodes {
                    self.visit(child);
                }
                self.source = source;
            }
            Node::AtRoot(nodes) => {
                for child in nodes {
                    self.visit(child);
                }
            }
        }
    }

    /// Lightning CSS rejects declarations directly in `@scope`, so they get wrapped in `&` rules.
    fn group_scope_declarations(&self, nodes: &mut Nodes<'a>) {
        let old = std::mem::replace(nodes, self.b.vec());
        let mut in_group = false;
        for mut child in old {
            if let Node::Context { nodes: children, .. } = &mut child {
                self.group_scope_declarations(children);
            }
            if matches!(child, Node::Decl { .. } | Node::Comment(_)) {
                if in_group && let Some(Node::Rule { nodes: group, .. }) = nodes.last_mut() {
                    group.push(child);
                } else {
                    nodes.push(Node::Rule { selector: "&", nodes: self.b.vec1(child) });
                    in_group = true;
                }
            } else {
                in_group = false;
                nodes.push(child);
            }
        }
    }

    fn emit(&mut self, node: Node<'a>) {
        match &self.cursor {
            Cursor::At(path) => {
                if let Node::Decl { property, .. } = &node
                    && !self.seen_props.insert(property)
                {
                    self.dedupe.insert(path.clone());
                }
                if let Some(c) = children_at_mut(&mut self.result, path) {
                    c.push(node);
                }
                return;
            }
            Cursor::Detached => {
                if let Node::Decl { property, .. } = &node {
                    self.seen_props.insert(property);
                }
                return;
            }
            Cursor::None => {}
        }

        if self.selector_stack.is_empty() && self.at_rule_stack.is_empty() {
            if let (Some(Node::AtRule { name: ln, params: lp, nodes: lc }), Node::AtRule { name, params, nodes }) =
                (self.result.last(), &node)
                && lc.is_empty()
                && nodes.is_empty()
                && ln == name
                && lp == params
            {
                return;
            }
            self.result.push(node);
            return;
        }

        self.seen_props.clear();
        if let Node::Decl { property, .. } = &node {
            self.seen_props.insert(property);
        }

        let mut target_path = Path::new();
        let mut offset = 0;
        {
            let mut target: &Nodes<'a> = &self.result;
            if matches!(target.last(), Some(Node::AtRule { .. })) {
                for (name, params) in &self.at_rule_stack {
                    let Some(Node::AtRule { name: ln, params: lp, nodes: children }) = target.last() else {
                        break;
                    };
                    if ln != name || lp != params {
                        break;
                    }
                    offset += 1;
                    target_path.push(target.len() - 1);
                    target = children;
                }
            }
        }

        let k = self.at_rule_stack.len() - offset;
        let mut built: Option<Node<'a>> = None;
        let mut nodes = Some(self.b.vec1(node));
        if let Some(&(selector, _)) = self.selector_stack.last() {
            if k == 0
                && let Some(target) = children_at_mut(&mut self.result, &target_path)
                && let Some(Node::Rule { selector: ls, nodes: children }) = target.last_mut()
                && *ls == selector
            {
                children.extend(nodes.take().into_iter().flatten());
                let mut path = target_path;
                path.push(target.len() - 1);
                self.dedupe.insert(path.clone());
                self.cursor = Cursor::At(path);
                return;
            }
            built = Some(Node::Rule { selector, nodes: nodes.take().unwrap_or_else(|| self.b.vec()) });
        }
        for i in (offset..self.at_rule_stack.len()).rev() {
            let (name, params) = self.at_rule_stack[i];
            let children = match built.take() {
                Some(r) => self.b.vec1(r),
                None => nodes.take().unwrap_or_else(|| self.b.vec()),
            };
            built = Some(Node::AtRule { name, params, nodes: children });
        }
        let Some(target) = children_at_mut(&mut self.result, &target_path) else {
            return;
        };
        match built {
            Some(root) => {
                target.push(root);
                let mut path = target_path;
                path.push(target.len() - 1);
                let depth = if self.selector_stack.is_empty() { k.saturating_sub(1) } else { k };
                path.extend(std::iter::repeat_n(0, depth));
                self.cursor = Cursor::At(path);
            }
            None => {
                target.extend(nodes.take().into_iter().flatten());
                self.cursor = Cursor::Detached;
            }
        }
    }
}

fn nest<'a>(
    ast: Nodes<'a>,
    at_rule_stack: Vec<(&'a str, &'a str)>,
    fragments: &[Option<Fragment<'a>>],
    alloc: &'a Allocator,
) -> (Nodes<'a>, Vec<Path>) {
    let mut n = Nester::new(Builder::new(alloc), at_rule_stack, fragments, ast.len());
    for node in ast {
        n.visit(node);
    }
    (n.result, n.dedupe.into_iter().collect())
}

fn dedupe_decls(ast: &mut Nodes<'_>, mut paths: Vec<Path>) {
    paths.sort_by(|a, b| b.cmp(a));
    for path in paths {
        let Some(nodes) = children_at_mut(ast, &path) else {
            continue;
        };
        let mut seen = FxHashSet::default();
        let mut i = nodes.len();
        while i > 0 {
            i -= 1;
            if let Node::Decl { property, value, important } = &nodes[i]
                && !seen.insert((*property, *value, *important))
            {
                nodes.remove(i);
            }
        }
    }
}
