use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use orisu_compiler::compiler::features;
use orisu_diagnostics::CATALOG;
use orisu_optimizer::polyfills;

use crate::harness::root;

/// Writes every generated file, or with `--check` fails when one is stale.
pub fn run(args: &[String]) -> Result<(), String> {
    let check = args.iter().any(|arg| arg == "--check");
    let root = root();
    check_assets(root)?;
    let outputs = [
        (root.join("packages/orisu/skills/orisu-diagnostics/SKILL.md"), orisu_diagnostics::render_skill()),
        (root.join("packages/orisu/src/codes.ts"), codes()),
        (root.join("packages/orisu/src/flags.ts"), flags()),
        (root.join("packages/orisu/src/merge-keys.ts"), merge_keys()),
        (root.join("crates/orisu_ast/src/generated.rs"), node_generated()),
        (root.join("crates/orisu_parser/src/selector_generated.rs"), snode_generated()),
        (root.join("crates/orisu_parser/src/value_generated.rs"), value_generated()),
    ];
    let mut stale: Vec<&PathBuf> = Vec::new();
    for (path, content) in &outputs {
        if fs::read_to_string(path).ok().as_deref() == Some(content.as_str()) {
            continue;
        }
        if check {
            stale.push(path);
            continue;
        }
        fs::create_dir_all(path.parent().expect("outputs live in directories")).map_err(|e| e.to_string())?;
        fs::write(path, content).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("wrote {}", path.trim_prefix(root).display());
    }
    if stale.is_empty() {
        return Ok(());
    }
    let list: Vec<String> = stale.iter().map(|path| path.trim_prefix(root).display().to_string()).collect();
    Err(format!("stale, run `cargo xtask codegen`: {}", list.join(", ")))
}

fn codes() -> String {
    let mut out =
        String::from("/** Every orisu diagnostic code, from the catalog in `orisu_diagnostics`. */\nexport type DiagnosticCode =\n");
    for entry in CATALOG {
        let _ = writeln!(out, "  | {:?}", entry.name);
    }
    out.pop();
    out.push_str(";\n");
    out
}

fn flags() -> String {
    let mut out = String::new();
    flag_object(
        &mut out,
        "What a compiled stylesheet uses, from `orisu_compiler::compiler::features`.",
        "Features",
        &[
            ("None", features::NONE),
            ("AtApply", features::AT_APPLY),
            ("AtImport", features::AT_IMPORT),
            ("ThemeFunction", features::THEME_FUNCTION),
            ("Utilities", features::UTILITIES),
            ("Variants", features::VARIANTS),
            ("AtTheme", features::AT_THEME),
        ],
    );
    out.push('\n');
    flag_object(
        &mut out,
        "Polyfills the compiler emits, from `orisu_optimizer::polyfills`.",
        "Polyfills",
        &[("None", polyfills::NONE), ("AtProperty", polyfills::AT_PROPERTY), ("ColorMix", polyfills::COLOR_MIX), ("All", polyfills::ALL)],
    );
    out
}

fn merge_keys() -> String {
    let mut out = String::from(
        "/** Variants whose relative order changes the generated selector, from `orisu_merge::ORDER_SENSITIVE`. */\nexport const ORDER_SENSITIVE: ReadonlySet<string> = new Set([\n",
    );
    for variant in orisu_merge::ORDER_SENSITIVE {
        let _ = writeln!(out, "  {variant:?},");
    }
    out.push_str("]);\n");
    out
}

#[derive(Clone, Copy)]
enum FieldKind {
    Str,
    VecNodes,
    Bool,
    OptStr,
    Ctx,
}

struct FieldSpec {
    bind: &'static str,
    kind: FieldKind,
}

struct VariantSpec {
    name: &'static str,
    tuple: bool,
    fields: &'static [FieldSpec],
}

use FieldKind::{Bool, Ctx, OptStr, Str, VecNodes};

const NODE_VARIANTS: &[VariantSpec] = &[
    VariantSpec {
        name: "Rule",
        tuple: false,
        fields: &[FieldSpec { bind: "selector", kind: Str }, FieldSpec { bind: "nodes", kind: VecNodes }],
    },
    VariantSpec {
        name: "AtRule",
        tuple: false,
        fields: &[
            FieldSpec { bind: "name", kind: Str },
            FieldSpec { bind: "params", kind: Str },
            FieldSpec { bind: "nodes", kind: VecNodes },
        ],
    },
    VariantSpec {
        name: "Decl",
        tuple: false,
        fields: &[
            FieldSpec { bind: "property", kind: Str },
            FieldSpec { bind: "value", kind: OptStr },
            FieldSpec { bind: "important", kind: Bool },
        ],
    },
    VariantSpec { name: "Comment", tuple: true, fields: &[FieldSpec { bind: "text", kind: Str }] },
    VariantSpec {
        name: "Context",
        tuple: false,
        fields: &[FieldSpec { bind: "ctx", kind: Ctx }, FieldSpec { bind: "nodes", kind: VecNodes }],
    },
    VariantSpec { name: "AtRoot", tuple: true, fields: &[FieldSpec { bind: "nodes", kind: VecNodes }] },
];

const SNODE_VARIANTS: &[VariantSpec] = &[
    VariantSpec { name: "List", tuple: true, fields: &[FieldSpec { bind: "n", kind: VecNodes }] },
    VariantSpec { name: "Combinator", tuple: true, fields: &[FieldSpec { bind: "v", kind: Str }] },
    VariantSpec { name: "Complex", tuple: true, fields: &[FieldSpec { bind: "n", kind: VecNodes }] },
    VariantSpec { name: "Compound", tuple: true, fields: &[FieldSpec { bind: "n", kind: VecNodes }] },
    VariantSpec { name: "Selector", tuple: true, fields: &[FieldSpec { bind: "v", kind: Str }] },
    VariantSpec {
        name: "Function",
        tuple: true,
        fields: &[FieldSpec { bind: "name", kind: Str }, FieldSpec { bind: "n", kind: VecNodes }],
    },
    VariantSpec { name: "Value", tuple: true, fields: &[FieldSpec { bind: "v", kind: Str }] },
];

const VALUE_VARIANTS: &[VariantSpec] = &[
    VariantSpec { name: "Word", tuple: true, fields: &[FieldSpec { bind: "v", kind: Str }] },
    VariantSpec {
        name: "Function",
        tuple: true,
        fields: &[FieldSpec { bind: "name", kind: Str }, FieldSpec { bind: "nodes", kind: VecNodes }],
    },
    VariantSpec { name: "Separator", tuple: true, fields: &[FieldSpec { bind: "v", kind: Str }] },
];

fn field_expr(field: &FieldSpec, free_clone: bool) -> String {
    match field.kind {
        FieldKind::Str => field.bind.to_owned(),
        FieldKind::Bool | FieldKind::OptStr | FieldKind::Ctx => format!("*{}", field.bind),
        FieldKind::VecNodes => {
            if free_clone {
                format!("clone_in({}, alloc)", field.bind)
            } else {
                format!("Vec::from_iter_in({}.iter().map(|item| item.clone_in(alloc)), alloc)", field.bind)
            }
        }
    }
}

fn variant_pattern(variant: &VariantSpec, ty: &str) -> String {
    let binds: Vec<&str> = variant.fields.iter().map(|f| f.bind).collect();
    if variant.tuple {
        format!("{ty}::{}({})", variant.name, binds.join(", "))
    } else {
        format!("{ty}::{} {{ {} }}", variant.name, binds.join(", "))
    }
}

fn variant_construct(variant: &VariantSpec, ty: &str, free_clone: bool) -> String {
    if variant.tuple {
        let exprs: Vec<String> = variant.fields.iter().map(|f| field_expr(f, free_clone)).collect();
        format!("{ty}::{}({})", variant.name, exprs.join(", "))
    } else {
        let parts: Vec<String> =
            variant
                .fields
                .iter()
                .map(|f| {
                    if matches!(f.kind, FieldKind::Str) { f.bind.to_owned() } else { format!("{}: {}", f.bind, field_expr(f, free_clone)) }
                })
                .collect();
        format!("{ty}::{} {{ {} }}", variant.name, parts.join(", "))
    }
}

fn children_arms(variants: &[VariantSpec], ty: &str) -> (String, &'static str) {
    let mut arms = Vec::new();
    let mut bind = "";
    for variant in variants {
        let Some(field) = variant.fields.iter().find(|f| matches!(f.kind, FieldKind::VecNodes)) else {
            continue;
        };
        bind = field.bind;
        if variant.tuple {
            let binds: Vec<&str> =
                variant.fields.iter().map(|f| if matches!(f.kind, FieldKind::VecNodes) { f.bind } else { "_" }).collect();
            arms.push(format!("{ty}::{}({})", variant.name, binds.join(", ")));
        } else {
            arms.push(format!("{ty}::{} {{ {}, .. }}", variant.name, field.bind));
        }
    }
    (arms.join(" | "), bind)
}

fn clone_arms(variants: &[VariantSpec], ty: &str, free_clone: bool) -> String {
    variants
        .iter()
        .map(|v| {
            let pattern = variant_pattern(v, ty);
            let construct = variant_construct(v, ty, free_clone);
            let line = format!("            {pattern} => {construct},");
            if line.len() > 140 {
                format!("            {pattern} => {{\n                {construct}\n            }}\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect()
}

fn children_impl(ty: &str, ret: &str, ret_mut: &str, variants: &[VariantSpec]) -> String {
    let (arms, bind) = children_arms(variants, ty);
    format!(
        "impl<'a> {ty}<'a> {{\n    pub fn children(&self) -> Option<&{ret}> {{\n        match self {{\n            {arms} => Some({bind}),\n            _ => None,\n        }}\n    }}\n\n    pub fn children_mut(&mut self) -> Option<&mut {ret_mut}> {{\n        match self {{\n            {arms} => Some({bind}),\n            _ => None,\n        }}\n    }}\n}}\n"
    )
}

fn clone_in_impl(ty: &str, variants: &[VariantSpec], free_clone: bool) -> String {
    let arms = clone_arms(variants, ty, free_clone);
    if ty == "Node" {
        format!(
            "impl<'a: 's, 's> CloneIn<'s> for Node<'a> {{\n    type Cloned = Node<'s>;\n\n    fn clone_in(&self, alloc: &'s Allocator) -> Node<'s> {{\n        match self {{\n{arms}        }}\n    }}\n}}\n"
        )
    } else {
        format!(
            "impl<'a> CloneIn<'a> for {ty}<'a> {{\n    type Cloned = Self;\n\n    fn clone_in(&self, alloc: &'a Allocator) -> Self {{\n        match self {{\n{arms}        }}\n    }}\n}}\n"
        )
    }
}

fn walk_fns(ty: &str, conditional: bool) -> String {
    let mut out = String::new();
    if conditional {
        out.push_str(&format!(
            "pub fn walk<'a>(ast: &[{ty}<'a>], f: &mut impl FnMut(&{ty}<'a>) -> bool) {{\n    for node in ast {{\n        if f(node)\n            && let Some(children) = node.children()\n        {{\n            walk(children, f);\n        }}\n    }}\n}}\n\npub fn walk_mut<'a>(ast: &mut [{ty}<'a>], f: &mut impl FnMut(&mut {ty}<'a>) -> bool) {{\n    for node in ast {{\n        if f(node)\n            && let Some(children) = node.children_mut()\n        {{\n            walk_mut(children, f);\n        }}\n    }}\n}}\n"
        ));
    } else {
        out.push_str(&format!(
            "pub fn walk_mut<'a>(ast: &mut [{ty}<'a>], f: &mut impl FnMut(&mut {ty}<'a>)) {{\n    for node in ast {{\n        f(node);\n        if let Some(children) = node.children_mut() {{\n            walk_mut(children, f);\n        }}\n    }}\n}}\n\npub fn walk<'a>(ast: &[{ty}<'a>], f: &mut impl FnMut(&{ty}<'a>)) {{\n    for node in ast {{\n        f(node);\n        if let Some(children) = node.children() {{\n            walk(children, f);\n        }}\n    }}\n}}\n"
        ));
    }
    out
}

const GENERATED_HEADER: &str =
    "//! Generated by `cargo xtask codegen` from the node schema in `xtask/src/codegen.rs`; do not edit by hand.\n\n";

fn node_generated() -> String {
    let mut out = String::from(GENERATED_HEADER);
    out.push_str("use crate::node::{Node, Nodes};\nuse orisu_allocator::{Allocator, CloneIn};\n\n");
    out.push_str(&children_impl("Node", "Nodes<'a>", "Nodes<'a>", NODE_VARIANTS));
    out.push('\n');
    out.push_str(&clone_in_impl("Node", NODE_VARIANTS, true));
    out.push_str(
        "\npub fn clone_in<'a: 's, 's>(nodes: &[Node<'a>], alloc: &'s Allocator) -> Nodes<'s> {\n    let mut out = orisu_allocator::Vec::with_capacity_in(nodes.len(), alloc);\n    out.extend(nodes.iter().map(|node| node.clone_in(alloc)));\n    out\n}\n\n",
    );
    out.push_str(&walk_fns("Node", true));
    out
}

fn snode_generated() -> String {
    let mut out = String::from(GENERATED_HEADER);
    out.push_str("use crate::selector::SNode;\nuse orisu_allocator::{Allocator, CloneIn, Vec};\n\n");
    out.push_str(&children_impl("SNode", "Vec<'a, SNode<'a>>", "Vec<'a, SNode<'a>>", SNODE_VARIANTS));
    out.push('\n');
    out.push_str(&clone_in_impl("SNode", SNODE_VARIANTS, false));
    out.push('\n');
    out.push_str(&walk_fns("SNode", false));
    out
}

fn value_generated() -> String {
    let mut out = String::from(GENERATED_HEADER);
    out.push_str("use crate::value::ValueNode;\nuse orisu_allocator::{Allocator, CloneIn, Vec};\n\n");
    out.push_str(&children_impl("ValueNode", "Vec<'a, ValueNode<'a>>", "Vec<'a, ValueNode<'a>>", VALUE_VARIANTS));
    out.push('\n');
    out.push_str(&clone_in_impl("ValueNode", VALUE_VARIANTS, false));
    out.push('\n');
    out.push_str(&walk_fns("ValueNode", false));
    out
}

fn flag_object(out: &mut String, doc: &str, name: &str, flags: &[(&str, u8)]) {
    let _ = writeln!(out, "/** {doc} */\nexport const {name} = {{");
    for (flag, value) in flags {
        let _ = writeln!(out, "  {flag}: {value},");
    }
    out.push_str("} as const;\n");
}

fn check_assets(root: &Path) -> Result<(), String> {
    let dir = root.join("crates/orisu_compat_tailwind/assets");
    let read = |name: &str| fs::read_to_string(dir.join(name)).map_err(|e| format!("{name}: {e}"));
    let theme = read("theme.css")?;
    let index = read("index.css")?;
    let preflight = read("preflight.css")?;
    let utilities = read("utilities.css")?;
    let theme_blocks = extract_blocks(&theme, "@theme");
    let index_blocks = extract_blocks(&index, "@theme");
    if theme_blocks.len() != index_blocks.len() {
        return Err(format!("index.css has {} @theme blocks, theme.css has {}", index_blocks.len(), theme_blocks.len()));
    }
    for (i, (expected, actual)) in theme_blocks.iter().zip(&index_blocks).enumerate() {
        if normalized_decls(expected) != normalized_decls(actual) {
            return Err(format!("index.css @theme block {i} differs from theme.css; theme.css is the source of truth"));
        }
    }
    let base = extract_blocks(&index, "@layer base").into_iter().next().ok_or_else(|| "index.css has no @layer base block".to_owned())?;
    if normalize_rules(&preflight) != normalize_rules(&base) {
        return Err("index.css @layer base differs from preflight.css; preflight.css is the source of truth".to_owned());
    }
    if !index.contains(utilities.trim()) {
        return Err("index.css does not contain utilities.css".to_owned());
    }
    Ok(())
}

fn extract_blocks(text: &str, marker: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(pos) = rest.find(marker) {
        let after = &rest[pos..];
        let Some(open) = after.find('{') else {
            break;
        };
        let start = open + 1;
        let bytes = after.as_bytes();
        let mut depth = 1;
        let mut quote = None;
        let mut end = None;
        let mut i = start;
        while i < bytes.len() {
            let b = bytes[i];
            match quote {
                Some(q) => {
                    if b == b'\\' {
                        i += 1;
                    } else if b == q {
                        quote = None;
                    }
                }
                None if b == b'\'' || b == b'"' => quote = Some(b),
                None if b == b'{' => depth += 1,
                None if b == b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        let Some(end) = end else {
            break;
        };
        out.push(after[start..end].to_owned());
        rest = &after[end + 1..];
    }
    out
}

fn strip_comments(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut quote = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                out.push(b as char);
                if b == b'\\' && i + 1 < bytes.len() {
                    i += 1;
                    out.push(bytes[i] as char);
                } else if b == q {
                    quote = None;
                }
            }
            None if b == b'\'' || b == b'"' => {
                quote = Some(b);
                out.push(b as char);
            }
            None if b == b'/' && bytes.get(i + 1) == Some(&b'*') => {
                let mut j = i + 2;
                while j + 1 < bytes.len() && !(bytes[j] == b'*' && bytes[j + 1] == b'/') {
                    j += 1;
                }
                out.push(' ');
                i = j + 1;
            }
            None => out.push(b as char),
        }
        i += 1;
    }
    out
}

fn normalized_decls(block: &str) -> Vec<String> {
    let clean = strip_comments(block);
    let bytes = clean.as_bytes();
    let mut decls = Vec::new();
    let mut depth = 0i32;
    let mut quote = None;
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == b'\\' {
                    i += 1;
                } else if b == q {
                    quote = None;
                }
            }
            None if b == b'\'' || b == b'"' => quote = Some(b),
            None if matches!(b, b'(' | b'[' | b'{') => depth += 1,
            None if matches!(b, b')' | b']' | b'}') => depth -= 1,
            None if b == b';' && depth == 0 => {
                decls.push(normalize_decl(&clean[start..i]));
                start = i + 1;
            }
            None => {}
        }
        i += 1;
    }
    let tail = normalize_decl(&clean[start..]);
    if !tail.is_empty() {
        decls.push(tail);
    }
    decls
}

fn normalize_decl(decl: &str) -> String {
    decl.split_whitespace().collect::<Vec<_>>().join(" ").replace('\'', "\"").replace("( ", "(").replace(" )", ")").replace(" ,", ",")
}

fn normalize_rules(text: &str) -> String {
    let collapsed = strip_comments(text).split_whitespace().collect::<Vec<_>>().join(" ").replace('\'', "\"");
    let chars: Vec<char> = collapsed.chars().collect();
    let mut out = String::with_capacity(collapsed.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == ' '
            && (chars.get(i.wrapping_sub(1)).is_some_and(|p| "{}();,:>+~".contains(*p))
                || chars.get(i + 1).is_some_and(|n| "{}();,:>+~".contains(*n)))
        {
            continue;
        }
        out.push(c);
    }
    out
}
