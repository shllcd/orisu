// Portions ported from Tailwind CSS (https://github.com/tailwindlabs/tailwindcss),
// MIT License, Copyright (c) Tailwind Labs, Inc.

use orisu_allocator::{AllocExt, Allocator, Vec};
use orisu_ast::Node;
use orisu_candidate::{Variant, VariantValue};
use orisu_parser::attribute_selector::is_valid_attribute_selector;
use orisu_parser::compare::Direction;
use orisu_parser::infer::is_positive_integer;
use orisu_parser::segment::segment;
use orisu_registry::utilities::Cx;
use orisu_registry::variants::{
    Apply, CompoundRules, Compounds, VariantValues, Variants, Wrapper, compare_by, compound_modifier, functional_value, is_relative,
    is_supports_function, negate_variant, quote_attribute_value, replace_body, rewrite_variant, space_logical_operators,
    static_variant_with, wrap_at_rule, wrap_rule,
};
use orisu_theme::Theme;

fn breakpoint<'a>(theme: &Theme<'a>, variant: &Variant<'a>) -> Option<&'a str> {
    let value = match *variant {
        Variant::Static { root } => return theme.resolve_value(Some(root), &["--breakpoint"]),
        Variant::Functional { value: Some(_), modifier: Some(_), .. } => return None,
        Variant::Functional { value: Some(VariantValue::Arbitrary(v)), .. } => Some(v),
        Variant::Functional { value: Some(VariantValue::Named(v)), .. } => theme.resolve_value(Some(v), &["--breakpoint"]),
        _ => None,
    };
    value.filter(|v| !v.is_empty() && !v.contains("var("))
}

fn container_width<'a>(theme: &Theme<'a>, variant: &Variant<'a>) -> Option<&'a str> {
    let value = match *variant {
        Variant::Functional { value: Some(VariantValue::Arbitrary(v)), .. } => Some(v),
        Variant::Functional { value: Some(VariantValue::Named(v)), .. } => theme.resolve_value(Some(v), &["--container"]),
        _ => None,
    };
    value.filter(|v| !v.is_empty() && !v.contains("var("))
}

fn content_properties<'a>(cx: &Cx<'a, '_>) -> Node<'a> {
    Node::AtRoot(cx.nodes([Node::AtRule {
        name: "@property",
        params: "--tw-content",
        nodes: cx.nodes([cx.decl("syntax", "\"*\""), cx.decl("initial-value", "\"\""), cx.decl("inherits", "false")]),
    }]))
}

fn pseudo_content<'a>(cx: &Cx<'a, '_>, node: &mut Node<'a>, selector: &'a str) -> Option<()> {
    replace_body(node, cx.alloc, |nodes| {
        let mut inner = Vec::with_capacity_in(nodes.len() + 2, cx.alloc);
        inner.push(content_properties(cx));
        inner.push(cx.decl("content", "var(--tw-content)"));
        inner.extend(nodes);
        cx.nodes([Node::Rule { selector, nodes: inner }])
    })
}

fn nth<'a>(v: &mut Variants<'a>, name: &'a str, pseudo: &'static str) {
    v.functional(name, Compounds::STYLE_RULES, move |cx, node, variant| {
        let (value, has_modifier) = functional_value(variant)?;
        if has_modifier {
            return None;
        }
        let value = match value {
            VariantValue::Named(v) if !is_positive_integer(v) => return None,
            VariantValue::Arbitrary(v) | VariantValue::Named(v) => v,
        };
        wrap_rule(cx, node, cx.cat(&["&:", pseudo, "(", value, ")"]))
    });
}

fn container_query<'a>(cx: &Cx<'a, '_>, node: &mut Node<'a>, variant: &Variant<'a>, op: &str) -> Option<()> {
    let value = container_width(cx.theme, variant)?;
    let params = match compound_modifier(variant) {
        Some(name) => cx.cat(&[name, " (width ", op, " ", value, ")"]),
        None => cx.cat(&["(width ", op, " ", value, ")"]),
    };
    wrap_at_rule(cx, node, "@container", params)
}

fn group_like<'a>(v: &mut Variants<'a>, name: &'a str, class: &'a str, combinator: &'static str) {
    v.compound(name, Compounds::STYLE_RULES, CompoundRules::default(), move |cx, node, variant| {
        if is_relative(variant) {
            return None;
        }
        let prefix = cx.theme.prefix().map_or(String::new(), |p| format!("{p}\\:"));
        let variant_selector = match compound_modifier(variant) {
            Some(modifier) => cx.cat(&[":where(.", &prefix, class, "\\/", modifier, ")"]),
            None => cx.cat(&[":where(.", &prefix, class, ")"]),
        };
        rewrite_variant(node, |selector| {
            let selector = selector.replace('&', variant_selector);
            if segment(&selector, b',').len() > 1 {
                return cx.cat(&[":is(:is(", &selector, ")", combinator, "&)"]);
            }
            cx.cat(&[":is(", &selector, combinator, "&)"])
        })
    });
    v.suggest(name, VariantValues::Compounds);
}

pub(super) fn register<'a>(v: &mut Variants<'a>, theme: &Theme<'a>, alloc: &'a Allocator) {
    static_variant_with(v, alloc, "*", &[":is(& > *)"], Compounds::NEVER);
    static_variant_with(v, alloc, "**", &[":is(& *)"], Compounds::NEVER);

    v.compound(
        "not",
        Compounds::STYLE_RULES | Compounds::AT_RULES,
        CompoundRules { single_child: true, modifier_in_value: true },
        negate_variant,
    );
    v.suggest("not", VariantValues::Compounds);

    group_like(v, "group", "group", " ");
    group_like(v, "peer", "peer", " ~ ");

    v.static_selectors(alloc, "first-letter", &["&::first-letter"]);
    v.static_selectors(alloc, "first-line", &["&::first-line"]);
    v.static_selectors(alloc, "marker", &["& *::marker", "&::marker", "& *::-webkit-details-marker", "&::-webkit-details-marker"]);
    v.static_selectors(alloc, "selection", &["& *::selection", "&::selection"]);
    v.static_selectors(alloc, "file", &["&::file-selector-button"]);
    v.static_selectors(alloc, "placeholder", &["&::placeholder"]);
    v.static_selectors(alloc, "backdrop", &["&::backdrop"]);
    v.static_selectors(alloc, "details-content", &["&::details-content"]);

    v.static_variant("before", Compounds::NEVER, |cx, node, _| pseudo_content(cx, node, "&::before"));
    v.static_variant("after", Compounds::NEVER, |cx, node, _| pseudo_content(cx, node, "&::after"));

    for (name, selector) in [
        ("first", "&:first-child"),
        ("last", "&:last-child"),
        ("only", "&:only-child"),
        ("odd", "&:nth-child(odd)"),
        ("even", "&:nth-child(even)"),
        ("first-of-type", "&:first-of-type"),
        ("last-of-type", "&:last-of-type"),
        ("only-of-type", "&:only-of-type"),
        ("visited", "&:visited"),
        ("target", "&:target"),
        ("open", "&:is([open], :popover-open, :open)"),
        ("default", "&:default"),
        ("checked", "&:checked"),
        ("indeterminate", "&:indeterminate"),
        ("placeholder-shown", "&:placeholder-shown"),
        ("autofill", "&:autofill"),
        ("optional", "&:optional"),
        ("required", "&:required"),
        ("valid", "&:valid"),
        ("invalid", "&:invalid"),
        ("user-valid", "&:user-valid"),
        ("user-invalid", "&:user-invalid"),
        ("in-range", "&:in-range"),
        ("out-of-range", "&:out-of-range"),
        ("read-only", "&:read-only"),
        ("empty", "&:empty"),
        ("focus-within", "&:focus-within"),
    ] {
        v.static_selectors(alloc, name, &[selector]);
    }
    v.static_variant("hover", Compounds::STYLE_RULES, |cx, node, _| {
        replace_body(node, cx.alloc, |nodes| {
            let media = Node::AtRule { name: "@media", params: "(hover: hover)", nodes };
            cx.nodes([Node::Rule { selector: "&:hover", nodes: cx.nodes([media]) }])
        })
    });
    for (name, selector) in [
        ("focus", "&:focus"),
        ("focus-visible", "&:focus-visible"),
        ("active", "&:active"),
        ("enabled", "&:enabled"),
        ("disabled", "&:disabled"),
        ("inert", "&:is([inert], [inert] *)"),
    ] {
        v.static_selectors(alloc, name, &[selector]);
    }

    v.compound("in", Compounds::STYLE_RULES, CompoundRules { modifier_in_value: true, ..CompoundRules::default() }, |cx, node, variant| {
        if compound_modifier(variant).is_some() {
            return None;
        }
        rewrite_variant(node, |selector| cx.cat(&[":where(", &selector.replace('&', "*"), ") &"]))
    });
    v.suggest("in", VariantValues::Compounds);
    v.compound(
        "has",
        Compounds::STYLE_RULES,
        CompoundRules { modifier_in_value: true, ..CompoundRules::default() },
        |cx, node, variant| {
            if compound_modifier(variant).is_some() {
                return None;
            }
            rewrite_variant(node, |selector| cx.cat(&["&:has(", &selector.replace('&', "*"), ")"]))
        },
    );
    v.suggest("has", VariantValues::Compounds);

    v.functional("aria", Compounds::STYLE_RULES, |cx, node, variant| {
        let (value, has_modifier) = functional_value(variant)?;
        if has_modifier {
            return None;
        }
        let selector = match value {
            VariantValue::Arbitrary(v) => cx.cat(&["[aria-", quote_attribute_value(cx.alloc, v), "]"]),
            VariantValue::Named(v) => cx.cat(&["[aria-", v, "=\"true\"]"]),
        };
        if !is_valid_attribute_selector(selector) {
            return None;
        }
        wrap_rule(cx, node, cx.cat(&["&", selector]))
    });
    v.suggest(
        "aria",
        VariantValues::List(&["busy", "checked", "disabled", "expanded", "hidden", "pressed", "readonly", "required", "selected"]),
    );
    v.functional("data", Compounds::STYLE_RULES, |cx, node, variant| {
        let (value, has_modifier) = functional_value(variant)?;
        if has_modifier {
            return None;
        }
        let (VariantValue::Arbitrary(value) | VariantValue::Named(value)) = value;
        let selector = cx.cat(&["[data-", quote_attribute_value(cx.alloc, value), "]"]);
        if !is_valid_attribute_selector(selector) {
            return None;
        }
        wrap_rule(cx, node, cx.cat(&["&", selector]))
    });
    nth(v, "nth", "nth-child");
    nth(v, "nth-last", "nth-last-child");
    nth(v, "nth-of-type", "nth-of-type");
    nth(v, "nth-last-of-type", "nth-last-of-type");

    v.functional("supports", Compounds::AT_RULES, |cx, node, variant| {
        let (value, has_modifier) = functional_value(variant)?;
        if has_modifier {
            return None;
        }
        let (VariantValue::Arbitrary(value) | VariantValue::Named(value)) = value;
        if is_supports_function(value) {
            return wrap_at_rule(cx, node, "@supports", space_logical_operators(cx.alloc, value));
        }
        let value = if value.contains(':') { value } else { cx.cat(&[value, ": var(--tw)"]) };
        let value = if value.starts_with('(') && value.ends_with(')') { value } else { cx.cat(&["(", value, ")"]) };
        wrap_at_rule(cx, node, "@supports", value)
    });

    v.static_selectors(alloc, "motion-safe", &["@media (prefers-reduced-motion: no-preference)"]);
    v.static_selectors(alloc, "motion-reduce", &["@media (prefers-reduced-motion: reduce)"]);
    v.static_selectors(alloc, "contrast-more", &["@media (prefers-contrast: more)"]);
    v.static_selectors(alloc, "contrast-less", &["@media (prefers-contrast: less)"]);

    v.group(compare_by(Direction::Desc, breakpoint), |v| {
        v.functional("max", Compounds::AT_RULES, |cx, node, variant| {
            if compound_modifier(variant).is_some() {
                return None;
            }
            let value = breakpoint(cx.theme, variant)?;
            wrap_at_rule(cx, node, "@media", cx.cat(&["(width < ", value, ")"]))
        });
    });
    v.suggest("max", VariantValues::Namespace("--breakpoint"));
    v.group(compare_by(Direction::Asc, breakpoint), |v| {
        for (key, value) in theme.namespace("--breakpoint") {
            let Some(key) = key else {
                continue;
            };
            let params = alloc.concat(&["(width >= ", value, ")"]);
            v.static_data(key, Compounds::AT_RULES, Apply::Wrap(alloc.alloc_slice_copy(&[Wrapper::AtRule("@media", params)])));
        }
        v.functional("min", Compounds::AT_RULES, |cx, node, variant| {
            if compound_modifier(variant).is_some() {
                return None;
            }
            let value = breakpoint(cx.theme, variant)?;
            wrap_at_rule(cx, node, "@media", cx.cat(&["(width >= ", value, ")"]))
        });
    });
    v.suggest("min", VariantValues::Namespace("--breakpoint"));

    v.group(compare_by(Direction::Desc, container_width), |v| {
        v.functional("@max", Compounds::AT_RULES, |cx, node, variant| container_query(cx, node, variant, "<"));
    });
    v.suggest("@max", VariantValues::Namespace("--container"));
    v.group(compare_by(Direction::Asc, container_width), |v| {
        v.functional("@", Compounds::AT_RULES, |cx, node, variant| container_query(cx, node, variant, ">="));
        v.functional("@min", Compounds::AT_RULES, |cx, node, variant| container_query(cx, node, variant, ">="));
    });
    v.suggest("@min", VariantValues::Namespace("--container"));
    v.suggest("@", VariantValues::Namespace("--container"));

    for (name, selector) in [
        ("portrait", "@media (orientation: portrait)"),
        ("landscape", "@media (orientation: landscape)"),
        ("ltr", "&:where(:dir(ltr), [dir=\"ltr\"], [dir=\"ltr\"] *)"),
        ("rtl", "&:where(:dir(rtl), [dir=\"rtl\"], [dir=\"rtl\"] *)"),
        ("dark", "@media (prefers-color-scheme: dark)"),
        ("starting", "@starting-style"),
        ("print", "@media print"),
        ("forced-colors", "@media (forced-colors: active)"),
        ("inverted-colors", "@media (inverted-colors: inverted)"),
        ("pointer-none", "@media (pointer: none)"),
        ("pointer-coarse", "@media (pointer: coarse)"),
        ("pointer-fine", "@media (pointer: fine)"),
        ("any-pointer-none", "@media (any-pointer: none)"),
        ("any-pointer-coarse", "@media (any-pointer: coarse)"),
        ("any-pointer-fine", "@media (any-pointer: fine)"),
        ("noscript", "@media (scripting: none)"),
    ] {
        v.static_selectors(alloc, name, &[selector]);
    }
}
