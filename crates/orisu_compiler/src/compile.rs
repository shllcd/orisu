// Portions ported from Tailwind CSS (https://github.com/tailwindlabs/tailwindcss),
// MIT License, Copyright (c) Tailwind Labs, Inc.

use crate::attributify::{resolve, retarget};
use crate::design_system::{Caches, DesignSystem, Session};
use orisu_allocator::{AllocExt, Allocator, ArenaString, CloneIn, Vec};
use orisu_ast::{Ctx, Node, Nodes};
use orisu_candidate::{Candidate, CandidateKind, Modifier, Variant, VariantValue};
use orisu_optimizer::Fragment;
use orisu_parser::compare::compare;
use orisu_parser::escape::{escape, escape_into};
use orisu_registry::property_order::property_order;
use orisu_registry::variants::{VariantKey, apply_variant};
use orisu_theme::Inline;
use rayon::prelude::*;
use rayon::{ThreadPool, ThreadPoolBuilder};
use smallvec::SmallVec;
use std::cmp::Ordering;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PropertySort<'a> {
    pub order: &'a [u16],
    pub count: u32,
}

#[derive(Debug)]
pub struct CompiledRule<'a> {
    pub node: Node<'a>,
    pub property_sort: PropertySort<'a>,
}

#[derive(Debug, Clone)]
pub struct NodeSorting<'a> {
    pub properties: PropertySort<'a>,
    pub variants: VariantKey<'a>,
    pub candidate: &'a str,
}

pub struct Compiled<'a> {
    pub ast_nodes: Nodes<'a>,
    pub sorting: std::vec::Vec<NodeSorting<'a>>,
}

/// The class selector of an attributified utility and the attribute selector replacing it.
type Retarget<'a> = &'a (&'a str, &'a str);

/// One rule of a compiled candidate, still shared with the session's cache.
pub struct Entry<'a> {
    rules: &'a [CompiledRule<'a>],
    index: usize,
    target: Option<Retarget<'a>>,
    pub sorting: NodeSorting<'a>,
}

impl<'a> Entry<'a> {
    pub fn node_in<'s>(&self, alloc: &'s Allocator) -> Node<'s>
    where
        'a: 's,
    {
        let mut node = self.rules[self.index].node.clone_in(alloc);
        if let Some(target) = self.target {
            retarget(&mut node, target.0, target.1, alloc);
        }
        node
    }

    /// The cached rule itself, or a copy in `alloc` when it needs retargeting.
    pub fn node_ref<'r, 's: 'r>(&'r self, alloc: &'s Allocator) -> &'r Node<'s>
    where
        'a: 's,
    {
        match self.target {
            None => &self.rules[self.index].node,
            Some(_) => alloc.alloc(self.node_in(alloc)),
        }
    }
}

pub fn compile_candidates<'a, 's>(
    raw_candidates: impl IntoIterator<Item = &'s str>,
    ds: &mut Session<'_, 'a>,
    respect_important: bool,
    on_invalid: impl FnMut(&str),
) -> Compiled<'a> {
    let entries = compile_entries(raw_candidates, ds, respect_important, on_invalid);
    let mut ast_nodes = Vec::with_capacity_in(entries.len(), ds.alloc);
    let mut sorting = std::vec::Vec::with_capacity(entries.len());
    for entry in entries {
        ast_nodes.push(entry.node_in(ds.alloc));
        sorting.push(entry.sorting);
    }
    Compiled { ast_nodes, sorting }
}

/// The rules of every valid candidate in output order.
pub fn compile_entries<'a, 's>(
    raw_candidates: impl IntoIterator<Item = &'s str>,
    ds: &mut Session<'_, 'a>,
    respect_important: bool,
    on_invalid: impl FnMut(&str),
) -> std::vec::Vec<Entry<'a>> {
    compile_entries_memoized(raw_candidates, None, ds, respect_important, true, on_invalid)
}

/// Like [`compile_entries`], skipping the compile cache when every candidate is known to be new.
pub(crate) fn compile_entries_memoized<'a, 's>(
    raw_candidates: impl IntoIterator<Item = &'s str>,
    count: Option<usize>,
    ds: &mut Session<'_, 'a>,
    respect_important: bool,
    memoized: bool,
    on_invalid: impl FnMut(&str),
) -> std::vec::Vec<Entry<'a>> {
    if memoized {
        return compile_entries_sequential(raw_candidates, ds, respect_important, true, on_invalid);
    }
    let raw_candidates = raw_candidates.into_iter();
    if let Some(count) = count.filter(|&count| count < PARALLEL_COMPILE_THRESHOLD) {
        ds.reserve(count);
        return compile_entries_sequential(raw_candidates, ds, respect_important, false, on_invalid);
    }
    let raw_candidates: std::vec::Vec<&'s str> = raw_candidates.collect();
    let Some(pool) = compile_pool().filter(|_| raw_candidates.len() >= PARALLEL_COMPILE_THRESHOLD) else {
        ds.reserve(raw_candidates.len());
        return compile_entries_sequential(raw_candidates, ds, respect_important, false, on_invalid);
    };
    compile_entries_parallel(raw_candidates, ds, respect_important, on_invalid, pool)
}

const PARALLEL_COMPILE_THRESHOLD: usize = 1024;
const PARALLEL_COMPILE_CHUNK: usize = 768;

/// Builds the parallel compile pool once: `RAYON_NUM_THREADS` when set, otherwise half the available parallelism.
fn compile_pool() -> Option<&'static ThreadPool> {
    static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let threads = std::env::var("RAYON_NUM_THREADS")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|&threads| threads > 0)
            .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |threads| threads.get().div_ceil(2)));
        (threads > 1).then(|| ThreadPoolBuilder::new().num_threads(threads).build().ok()).flatten()
    })
    .as_ref()
}

fn compile_entries_sequential<'a, 's>(
    raw_candidates: impl IntoIterator<Item = &'s str>,
    ds: &mut Session<'_, 'a>,
    respect_important: bool,
    memoized: bool,
    mut on_invalid: impl FnMut(&str),
) -> std::vec::Vec<Entry<'a>> {
    let raw_candidates = raw_candidates.into_iter();
    let (lower, _) = raw_candidates.size_hint();
    let mut matches: std::vec::Vec<(&'a str, &'a [Candidate<'a>], Option<Retarget<'a>>)> = std::vec::Vec::with_capacity(lower);
    let any_invalid = !ds.invalid_candidates.is_empty();
    for raw in raw_candidates {
        if any_invalid && ds.invalid_candidates.contains(raw) {
            on_invalid(raw);
            continue;
        }
        let attribute = ds.attributify.as_ref().and_then(|attributify| resolve(attributify, raw));
        let (raw, candidates, target) = match attribute {
            Some((utility, selector)) => {
                let candidates = ds.parse_candidate(&utility).1;
                let class = ds.alloc.concat(&[".", &escape(&utility)]);
                let target: Retarget<'a> = ds.alloc.alloc((class, ds.alloc.str(&selector)));
                (ds.alloc.str(raw), candidates, Some(target))
            }
            None => {
                let (raw, candidates) = ds.parse_candidate(raw);
                (raw, candidates, None)
            }
        };
        if candidates.is_empty() {
            on_invalid(raw);
            continue;
        }
        matches.push((raw, candidates, target));
    }

    let mut entries = std::vec::Vec::with_capacity(matches.len());
    for (raw, candidates, target) in matches {
        let mut found = false;
        for candidate in candidates {
            let rules = if memoized {
                ds.compile_ast_nodes(candidate, respect_important)
            } else {
                ds.compile_ast_nodes_uncached(candidate, respect_important)
            };
            if rules.is_empty() {
                continue;
            }
            found = true;
            let variants = ds.variants.sort_key(&ds.theme, candidate.variants);
            for (index, rule) in rules.iter().enumerate() {
                let sorting = NodeSorting { properties: rule.property_sort, variants: variants.clone(), candidate: raw };
                entries.push(Entry { rules, index, target, sorting });
            }
        }
        if !found {
            on_invalid(raw);
        }
    }

    let ds = ds.ds;
    entries.sort_by(|a, z| compare_sorting(ds, &a.sorting, &z.sorting));
    entries
}

struct CandidateRules<'a> {
    rules: &'a [CompiledRule<'a>],
    variants: &'a [&'a Variant<'a>],
}

enum Outcome<'a> {
    Invalid,
    Compiled { target: Option<(String, String)>, candidates: std::vec::Vec<CandidateRules<'a>> },
}

/// A chunk's work, allocated in `alloc`, which must outlive every reference in `outcomes`.
struct WorkerBatch {
    outcomes: std::vec::Vec<Outcome<'static>>,
    chunks: std::vec::Vec<(usize, usize)>,
    alloc: Box<Allocator>,
}

fn compile_chunk<'a>(chunk: &[(&str, bool)], ds: &DesignSystem<'a>, inline: Inline, respect_important: bool) -> WorkerBatch {
    let alloc = Box::new(Allocator::default());
    let mut caches = Caches::new(&alloc);
    // SAFETY: `DesignSystem` has no interior mutability and is only read through `&`, so nothing allocated in the
    // shorter-lived worker arena can be stored into it; this only narrows the lifetime as covariance would.
    let ds = unsafe { std::mem::transmute::<&DesignSystem<'a>, &DesignSystem<'_>>(ds) };
    let mut session = Session::new(ds, &alloc, &mut caches);
    let mut session = session.with_inline(inline);
    let mut outcomes = std::vec::Vec::with_capacity(chunk.len());
    for &(raw, skip) in chunk {
        if skip {
            outcomes.push(Outcome::Invalid);
            continue;
        }
        let attribute = session.attributify.as_ref().and_then(|attributify| resolve(attributify, raw));
        let (raw, target) = match attribute {
            Some((utility, selector)) => {
                let class = format!(".{}", escape(&utility));
                (session.alloc.str(&utility), Some((class, selector)))
            }
            None => (session.alloc.str(raw), None),
        };
        let candidates = orisu_candidate::parse_candidate(raw, &mut session);
        if candidates.is_empty() {
            outcomes.push(Outcome::Invalid);
            continue;
        }
        let mut compiled = std::vec::Vec::new();
        for candidate in &candidates {
            let rules = session.compile_ast_nodes_uncached(candidate, respect_important);
            if rules.is_empty() {
                continue;
            }
            compiled.push(CandidateRules { rules, variants: candidate.variants });
        }
        if compiled.is_empty() {
            outcomes.push(Outcome::Invalid);
        } else {
            outcomes.push(Outcome::Compiled { target, candidates: compiled });
        }
    }
    // SAFETY: no allocations from `alloc` follow while the iterator is alive and the arena stores only values read
    // through shared references.
    let chunks = unsafe { alloc.iter_allocated_chunks_raw() }.map(|(ptr, len)| (ptr as usize, ptr as usize + len)).collect();
    // SAFETY: every reference in `outcomes` points into `alloc`'s chunks or the design system's data. `alloc` is moved
    // into the returned `WorkerBatch` alongside `outcomes`; the caller clones the outcomes into its own arena before
    // the batch, and its `alloc`, are dropped.
    let outcomes = unsafe { std::mem::transmute::<std::vec::Vec<Outcome<'_>>, std::vec::Vec<Outcome<'static>>>(outcomes) };
    WorkerBatch { outcomes, chunks, alloc }
}

fn compile_entries_parallel<'a, 's>(
    raw_candidates: std::vec::Vec<&'s str>,
    ds: &mut Session<'_, 'a>,
    respect_important: bool,
    mut on_invalid: impl FnMut(&str),
    pool: &ThreadPool,
) -> std::vec::Vec<Entry<'a>> {
    let any_invalid = !ds.invalid_candidates.is_empty();
    let tasks: std::vec::Vec<(&str, bool)> =
        raw_candidates.iter().map(|&raw| (raw, any_invalid && ds.invalid_candidates.contains(raw))).collect();
    let system = ds.ds;
    let inline = ds.inline();
    let batches: std::vec::Vec<WorkerBatch> = pool.install(|| {
        tasks.par_chunks(PARALLEL_COMPILE_CHUNK).map(|chunk| compile_chunk(chunk, system, inline, respect_important)).collect()
    });
    let mut entries = std::vec::Vec::with_capacity(tasks.len());
    let mut tasks = tasks.iter();
    for batch in batches {
        let WorkerBatch { outcomes, chunks, alloc } = batch;
        for outcome in outcomes {
            let &(raw, _) = tasks.next().expect("one outcome per task");
            match outcome {
                Outcome::Invalid => on_invalid(raw),
                Outcome::Compiled { target, candidates } => {
                    let target = target.map(|(class, selector)| {
                        let class: &'a str = ds.alloc.str(&class);
                        let selector: &'a str = ds.alloc.str(&selector);
                        let target: Retarget<'a> = ds.alloc.alloc((class, selector));
                        target
                    });
                    let candidate = ds.alloc.str(raw);
                    for CandidateRules { rules, variants } in candidates {
                        let rules = clone_rules(rules, &chunks, ds.alloc);
                        let variants = clone_variants(variants, &chunks, ds.alloc);
                        let variants = ds.variants.sort_key(&ds.theme, &variants);
                        for (index, rule) in rules.iter().enumerate() {
                            let sorting = NodeSorting { properties: rule.property_sort, variants: variants.clone(), candidate };
                            entries.push(Entry { rules, index, target, sorting });
                        }
                    }
                }
            }
        }
        drop(alloc);
    }
    let system = ds.ds;
    entries.sort_by(|a, z| compare_sorting(system, &a.sorting, &z.sorting));
    entries
}

fn copy_str<'a>(value: &'static str, chunks: &[(usize, usize)], alloc: &'a Allocator) -> &'a str {
    if value.is_empty() {
        return "";
    }
    let start = value.as_ptr() as usize;
    let end = start + value.len();
    if chunks.iter().any(|&(lo, hi)| start >= lo && end <= hi) {
        return alloc.str(value);
    }
    // SAFETY: a string outside the worker chunks lives in the caller's arena, the design system or a static, all of
    // which outlive `'a`; only the worker arena's own strings need a copy.
    unsafe { std::mem::transmute::<&'static str, &'a str>(value) }
}

fn clone_rules<'a>(rules: &[CompiledRule<'static>], chunks: &[(usize, usize)], alloc: &'a Allocator) -> &'a [CompiledRule<'a>] {
    let mut out = std::vec::Vec::with_capacity(rules.len());
    for rule in rules {
        let property_sort = PropertySort { order: alloc.alloc_slice_copy(rule.property_sort.order), count: rule.property_sort.count };
        out.push(CompiledRule { node: clone_node(&rule.node, chunks, alloc), property_sort });
    }
    alloc.alloc_slice_fill_iter(out)
}

fn clone_nodes<'a>(nodes: &[Node<'static>], chunks: &[(usize, usize)], alloc: &'a Allocator) -> Nodes<'a> {
    let mut out = Vec::with_capacity_in(nodes.len(), alloc);
    out.extend(nodes.iter().map(|node| clone_node(node, chunks, alloc)));
    out
}

fn clone_node<'a>(node: &Node<'static>, chunks: &[(usize, usize)], alloc: &'a Allocator) -> Node<'a> {
    match node {
        Node::Rule { selector, nodes } => {
            Node::Rule { selector: copy_str(selector, chunks, alloc), nodes: clone_nodes(nodes, chunks, alloc) }
        }
        Node::AtRule { name, params, nodes } => Node::AtRule {
            name: copy_str(name, chunks, alloc),
            params: copy_str(params, chunks, alloc),
            nodes: clone_nodes(nodes, chunks, alloc),
        },
        Node::Decl { property, value, important } => Node::Decl {
            property: copy_str(property, chunks, alloc),
            value: value.map(|value| copy_str(value, chunks, alloc)),
            important: *important,
        },
        Node::Comment(text) => Node::Comment(copy_str(text, chunks, alloc)),
        Node::Context { ctx, nodes } => Node::Context {
            ctx: Ctx {
                base: ctx.base.map(|s| copy_str(s, chunks, alloc)),
                source_base: ctx.source_base.map(|s| copy_str(s, chunks, alloc)),
                reference: ctx.reference,
                theme: ctx.theme,
                source: ctx.source,
            },
            nodes: clone_nodes(nodes, chunks, alloc),
        },
        Node::AtRoot(nodes) => Node::AtRoot(clone_nodes(nodes, chunks, alloc)),
    }
}

fn clone_variants<'a>(variants: &[&'static Variant<'static>], chunks: &[(usize, usize)], alloc: &'a Allocator) -> Vec<'a, &'a Variant<'a>> {
    Vec::from_iter_in(variants.iter().map(|variant| clone_variant(variant, chunks, alloc)), alloc)
}

fn clone_variant<'a>(variant: &'static Variant<'static>, chunks: &[(usize, usize)], alloc: &'a Allocator) -> &'a Variant<'a> {
    let cloned = match variant {
        Variant::Arbitrary { selector, relative } => {
            Variant::Arbitrary { selector: copy_str(selector, chunks, alloc), relative: *relative }
        }
        Variant::Static { root } => Variant::Static { root: copy_str(root, chunks, alloc) },
        Variant::Functional { root, value, modifier } => Variant::Functional {
            root: copy_str(root, chunks, alloc),
            value: clone_variant_value(*value, chunks, alloc),
            modifier: clone_modifier(*modifier, chunks, alloc),
        },
        Variant::Compound { root, modifier, variant } => Variant::Compound {
            root: copy_str(root, chunks, alloc),
            modifier: clone_modifier(*modifier, chunks, alloc),
            variant: clone_variant(variant, chunks, alloc),
        },
    };
    alloc.alloc(cloned)
}

fn clone_variant_value<'a>(
    value: Option<VariantValue<'static>>,
    chunks: &[(usize, usize)],
    alloc: &'a Allocator,
) -> Option<VariantValue<'a>> {
    value.map(|value| match value {
        VariantValue::Arbitrary(value) => VariantValue::Arbitrary(copy_str(value, chunks, alloc)),
        VariantValue::Named(value) => VariantValue::Named(copy_str(value, chunks, alloc)),
    })
}

fn clone_modifier<'a>(modifier: Option<Modifier<'static>>, chunks: &[(usize, usize)], alloc: &'a Allocator) -> Option<Modifier<'a>> {
    modifier.map(|modifier| match modifier {
        Modifier::Arbitrary(value) => Modifier::Arbitrary(copy_str(value, chunks, alloc)),
        Modifier::Named(value) => Modifier::Named(copy_str(value, chunks, alloc)),
    })
}

/// Merges `fresh`, already in output order, into `entries` as if both had been sorted together with `fresh` last.
pub(crate) fn insert_sorted<'a>(
    entries: &mut std::vec::Vec<Entry<'a>>,
    fragments: &mut std::vec::Vec<Option<Fragment<'a>>>,
    fresh: std::vec::Vec<Entry<'a>>,
    ds: &DesignSystem<'a>,
) {
    if entries.is_empty() {
        *entries = fresh;
        fragments.extend(std::iter::repeat_with(|| None).take(entries.len()));
        return;
    }
    entries.reserve(fresh.len());
    fragments.reserve(fresh.len());
    let mut from = 0;
    for entry in fresh {
        let at = from + entries[from..].partition_point(|e| compare_sorting(ds, &e.sorting, &entry.sorting).is_le());
        entries.insert(at, entry);
        fragments.insert(at, None);
        from = at + 1;
    }
}

fn compare_sorting<'a>(ds: &DesignSystem<'a>, a: &NodeSorting<'a>, z: &NodeSorting<'a>) -> Ordering {
    ds.variants
        .compare_keys(&ds.theme, &a.variants, &z.variants)
        .then_with(|| {
            let (ao, zo) = (a.properties.order, z.properties.order);
            let offset = ao.iter().zip(zo.iter()).take_while(|(x, y)| x == y).count();
            match (ao.get(offset), zo.get(offset)) {
                (Some(x), Some(y)) => x.cmp(y),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => Ordering::Equal,
            }
        })
        .then_with(|| z.properties.count.cmp(&a.properties.count))
        .then_with(|| compare(a.candidate, z.candidate))
}

pub(crate) fn compile_ast_nodes<'a>(
    candidate: &Candidate<'a>,
    ds: &Session<'_, 'a>,
    respect_important: bool,
) -> std::vec::Vec<CompiledRule<'a>> {
    let asts = compile_base_utility(candidate, ds);
    if asts.is_empty() {
        return std::vec::Vec::new();
    }
    let respect_important = ds.important && respect_important;
    let mut selector = ArenaString::with_capacity_in(candidate.raw.len() + 1, ds.alloc);
    selector.push('.');
    escape_into(candidate.raw, &mut selector);
    let selector = selector.into_bump_str();

    let cx = ds.cx();
    let mut rules = std::vec::Vec::with_capacity(asts.len());
    for mut nodes in asts {
        let property_sort = property_sort(&nodes, ds.alloc);
        if candidate.important || respect_important {
            apply_important(&mut nodes);
        }
        let mut node = Node::Rule { selector, nodes };
        for variant in candidate.variants {
            if apply_variant(&cx, &mut node, variant, &ds.variants, 0).is_none() {
                return std::vec::Vec::new();
            }
        }
        rules.push(CompiledRule { node, property_sort });
    }
    rules
}

fn compile_base_utility<'a>(candidate: &Candidate<'a>, ds: &Session<'_, 'a>) -> SmallVec<[Nodes<'a>; 1]> {
    let mut asts = SmallVec::new();
    let cx = ds.cx();
    if let CandidateKind::Arbitrary { property, value, modifier } = candidate.kind {
        if let Some(value) = cx.as_color(value, modifier) {
            asts.push(cx.nodes([cx.decl(property, value)]));
        }
        return asts;
    }
    asts.extend(ds.utilities.matching(candidate).filter_map(|utility| utility.run(&cx, candidate)));
    asts
}

fn apply_important(ast: &mut [Node<'_>]) {
    for node in ast {
        match node {
            Node::Decl { important, .. } => *important = true,
            Node::Rule { nodes, .. } | Node::AtRule { nodes, .. } => apply_important(nodes),
            _ => {}
        }
    }
}

fn property_sort<'a>(nodes: &[Node<'_>], alloc: &'a Allocator) -> PropertySort<'a> {
    let mut order: SmallVec<[u16; 8]> = SmallVec::new();
    let mut count = 0;
    let mut queue: SmallVec<[&Node<'_>; 16]> = nodes.iter().collect();
    let mut next = 0;
    let mut seen_tw_sort = false;
    while let Some(node) = queue.get(next).copied() {
        next += 1;
        match node {
            Node::Decl { property, value: Some(value), .. } => {
                count += 1;
                if seen_tw_sort {
                    continue;
                }
                if *property == "--tw-sort"
                    && let Some(idx) = property_order(value)
                {
                    order.push(idx);
                    seen_tw_sort = true;
                    continue;
                }
                if let Some(idx) = property_order(property) {
                    order.push(idx);
                }
            }
            Node::Rule { nodes, .. } | Node::AtRule { nodes, .. } => queue.extend(nodes.iter()),
            _ => {}
        }
    }
    order.sort_unstable();
    order.dedup();
    PropertySort { order: alloc.alloc_slice_copy(&order), count }
}
