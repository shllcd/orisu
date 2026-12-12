use super::{arbitrary_type, push_alpha_replaced_drop_shadow};
use orisu_allocator::Vec;
use orisu_ast::Node;
use orisu_candidate::{CandidateKind, Modifier, UtilityValue};
use orisu_parser::infer::{DataType, is_multiple_of_quarter};
use orisu_parser::segment::segment;
use orisu_registry::utilities::{BareValue, Cx, DefaultValue, Functional, Registrar, STEPS_OF_5, Suggest, template_nodes};

const FILTER_VALUE: &str = "var(--tw-blur, ) var(--tw-brightness, ) var(--tw-contrast, ) var(--tw-grayscale, ) var(--tw-hue-rotate, ) var(--tw-invert, ) var(--tw-saturate, ) var(--tw-sepia, ) var(--tw-drop-shadow, )";

const BACKDROP_FILTER_VALUE: &str = "var(--tw-backdrop-blur, ) var(--tw-backdrop-brightness, ) var(--tw-backdrop-contrast, ) var(--tw-backdrop-grayscale, ) var(--tw-backdrop-hue-rotate, ) var(--tw-backdrop-invert, ) var(--tw-backdrop-opacity, ) var(--tw-backdrop-saturate, ) var(--tw-backdrop-sepia, )";

const FILTER_PROPERTIES: &[(&str, Option<&str>, Option<&str>)] = &[
    ("--tw-blur", None, None),
    ("--tw-brightness", None, None),
    ("--tw-contrast", None, None),
    ("--tw-grayscale", None, None),
    ("--tw-hue-rotate", None, None),
    ("--tw-invert", None, None),
    ("--tw-opacity", None, None),
    ("--tw-saturate", None, None),
    ("--tw-sepia", None, None),
    ("--tw-drop-shadow", None, None),
    ("--tw-drop-shadow-color", None, None),
    ("--tw-drop-shadow-alpha", Some("100%"), Some("<percentage>")),
    ("--tw-drop-shadow-size", None, None),
];

const BACKDROP_FILTER_PROPERTIES: &[(&str, Option<&str>, Option<&str>)] = &[
    ("--tw-backdrop-blur", None, None),
    ("--tw-backdrop-brightness", None, None),
    ("--tw-backdrop-contrast", None, None),
    ("--tw-backdrop-grayscale", None, None),
    ("--tw-backdrop-hue-rotate", None, None),
    ("--tw-backdrop-invert", None, None),
    ("--tw-backdrop-opacity", None, None),
    ("--tw-backdrop-saturate", None, None),
    ("--tw-backdrop-sepia", None, None),
];

fn filter_properties<'a>(cx: &Cx<'a, '_>) -> Node<'a> {
    template_nodes(cx, FILTER_PROPERTIES, &[], "").into_iter().next().unwrap()
}

type Bare = BareValue;

fn filter_pair<'a>(
    r: &mut Registrar<'a, '_>,
    name: &str,
    bare: Bare,
    default: Option<&'static str>,
    negative: bool,
    values: &'static [&'static str],
) {
    let open = r.cat(&[name, "("]);
    for is_backdrop in [false, true] {
        let full = if is_backdrop { format!("backdrop-{name}") } else { name.to_owned() };
        let var = r.cat(&["--tw-", &full]);
        let keys = if is_backdrop { r.keys(&[&format!("--{full}"), &format!("--{name}")]) } else { r.keys(&[&format!("--{name}")]) };
        let wrapped = r.cat(&[open, "{value})"]);
        let decls = if is_backdrop {
            r.decls(&[(var, wrapped), ("-webkit-backdrop-filter", BACKDROP_FILTER_VALUE), ("backdrop-filter", BACKDROP_FILTER_VALUE)])
        } else {
            r.decls(&[(var, wrapped), ("filter", FILTER_VALUE)])
        };
        let properties = if is_backdrop { BACKDROP_FILTER_PROPERTIES } else { FILTER_PROPERTIES };
        let mut desc = Functional::template(properties, decls).keys(keys).bare_kind(bare);
        if let Some(default) = default {
            desc = desc.default_value(DefaultValue::Value(default));
        }
        desc.supports_negative = negative;
        r.functional(&full, desc);
    }
    for is_backdrop in [false, true] {
        let full = if is_backdrop { format!("backdrop-{name}") } else { name.to_owned() };
        let keys = if is_backdrop { r.keys(&[&format!("--{full}"), &format!("--{name}")]) } else { r.keys(&[&format!("--{name}")]) };
        let has_default = default.is_some();
        r.suggest(&full, vec![Suggest::values(values).keys(keys).default_value(has_default)]);
    }
}

pub(super) fn register<'a>(r: &mut Registrar<'a, '_>) {
    r.functional_fn("filter", |cx, c| {
        let CandidateKind::Functional { value, modifier: None, .. } = c.kind else {
            return None;
        };
        match value {
            None => Some(template_nodes(cx, FILTER_PROPERTIES, &[("filter", FILTER_VALUE)], "")),
            Some(UtilityValue::Arbitrary { value, .. }) => cx.one("filter", value),
            Some(UtilityValue::Named { value: "none", .. }) => cx.one("filter", "none"),
            Some(UtilityValue::Named { .. }) => None,
        }
    });
    r.functional_fn("backdrop-filter", |cx, c| {
        let CandidateKind::Functional { value, modifier: None, .. } = c.kind else {
            return None;
        };
        let value = match value {
            None => {
                return Some(template_nodes(
                    cx,
                    BACKDROP_FILTER_PROPERTIES,
                    &[("-webkit-backdrop-filter", BACKDROP_FILTER_VALUE), ("backdrop-filter", BACKDROP_FILTER_VALUE)],
                    "",
                ));
            }
            Some(UtilityValue::Arbitrary { value, .. }) => value,
            Some(UtilityValue::Named { value: "none", .. }) => "none",
            Some(UtilityValue::Named { .. }) => return None,
        };
        Some(cx.nodes([cx.decl("-webkit-backdrop-filter", value), cx.decl("backdrop-filter", value)]))
    });

    r.functional(
        "blur",
        Functional::template(FILTER_PROPERTIES, &[("--tw-blur", "blur({value})"), ("filter", FILTER_VALUE)])
            .keys(&["--blur"])
            .static_nodes(&["none"], |cx, _| {
                Some(template_nodes(cx, FILTER_PROPERTIES, &[("--tw-blur", " "), ("filter", FILTER_VALUE)], ""))
            }),
    );
    r.functional(
        "backdrop-blur",
        Functional::template(
            BACKDROP_FILTER_PROPERTIES,
            &[
                ("--tw-backdrop-blur", "blur({value})"),
                ("-webkit-backdrop-filter", BACKDROP_FILTER_VALUE),
                ("backdrop-filter", BACKDROP_FILTER_VALUE),
            ],
        )
        .keys(&["--backdrop-blur", "--blur"])
        .static_nodes(&["none"], |cx, _| {
            Some(template_nodes(
                cx,
                BACKDROP_FILTER_PROPERTIES,
                &[
                    ("--tw-backdrop-blur", " "),
                    ("-webkit-backdrop-filter", BACKDROP_FILTER_VALUE),
                    ("backdrop-filter", BACKDROP_FILTER_VALUE),
                ],
                "",
            ))
        }),
    );
    filter_pair(r, "brightness", BareValue::Percent, None, false, &["0", "50", "75", "90", "95", "100", "105", "110", "125", "150", "200"]);
    filter_pair(r, "contrast", BareValue::Percent, None, false, &["0", "50", "75", "100", "125", "150", "200"]);
    filter_pair(r, "grayscale", BareValue::Percent, Some("100%"), false, &["0", "25", "50", "75", "100"]);
    filter_pair(r, "hue-rotate", BareValue::Deg, None, true, &["0", "15", "30", "60", "90", "180"]);
    filter_pair(r, "invert", BareValue::Percent, Some("100%"), false, &["0", "25", "50", "75", "100"]);
    filter_pair(r, "saturate", BareValue::Percent, None, false, &["0", "50", "100", "150", "200"]);
    filter_pair(r, "sepia", BareValue::Percent, Some("100%"), false, &["0", "50", "100"]);

    r.static_template("drop-shadow-none", FILTER_PROPERTIES, &[("--tw-drop-shadow", " "), ("filter", FILTER_VALUE)]);
    r.functional_fn("drop-shadow", |cx, c| {
        let CandidateKind::Functional { value, modifier, .. } = c.kind else {
            return None;
        };
        let alpha = match modifier {
            Some(Modifier::Arbitrary(v)) => Some(v),
            Some(Modifier::Named(v)) if is_multiple_of_quarter(v) => Some(cx.cat(&[v, "%"])),
            _ => None,
        };
        let sized = |value: &'a str, shadow: &'a str| {
            let mut nodes = Vec::with_capacity_in(6, cx.alloc);
            nodes.push(filter_properties(cx));
            nodes.push(cx.decl_opt("--tw-drop-shadow-alpha", alpha));
            push_alpha_replaced_drop_shadow(cx, &mut nodes, "--tw-drop-shadow-size", value, alpha, "--tw-drop-shadow-color");
            nodes.push(cx.decl("--tw-drop-shadow", shadow));
            nodes.push(cx.decl("filter", FILTER_VALUE));
            Some(nodes)
        };
        let drop_shadows = |resolved: &str| {
            let parts: std::vec::Vec<String> = segment(resolved, b',').into_iter().map(|v| format!("drop-shadow({v})")).collect();
            cx.str(&parts.join(" "))
        };
        let colored = |color: &'a str| {
            Some(cx.nodes([
                filter_properties(cx),
                cx.decl("--tw-drop-shadow-color", color),
                cx.decl("--tw-drop-shadow", "var(--tw-drop-shadow-size)"),
            ]))
        };
        let Some(value) = value else {
            let value = cx.theme.get(&["--drop-shadow"])?;
            let resolved = cx.resolve(None, &["--drop-shadow"])?;
            if modifier.is_some() && alpha.is_none() {
                return None;
            }
            return sized(value, drop_shadows(resolved));
        };
        let value = match value {
            UtilityValue::Arbitrary { data_type, value } => {
                if arbitrary_type(data_type, value, &[DataType::Color]) == Some("color") {
                    let color = cx.as_color(value, modifier)?;
                    return colored(cx.with_alpha(color, "var(--tw-drop-shadow-alpha)"));
                }
                if modifier.is_some() && alpha.is_none() {
                    return None;
                }
                return sized(value, "var(--tw-drop-shadow-size)");
            }
            UtilityValue::Named { value, .. } => value,
        };
        let theme_value = cx.theme.get(&[&format!("--drop-shadow-{value}")]).filter(|v| !v.is_empty());
        let resolved = cx.resolve(Some(value), &["--drop-shadow"]).filter(|v| !v.is_empty());
        if let (Some(theme_value), Some(resolved)) = (theme_value, resolved) {
            if modifier.is_some() && alpha.is_none() {
                return None;
            }
            if alpha.is_some() {
                return sized(theme_value, "var(--tw-drop-shadow-size)");
            }
            return sized(theme_value, drop_shadows(resolved));
        }
        let color = cx.resolve_theme_color(value, modifier, &["--drop-shadow-color", "--color"])?;
        if color == "inherit" {
            return colored("inherit");
        }
        colored(cx.with_alpha(color, "var(--tw-drop-shadow-alpha)"))
    });
    r.suggest("drop-shadow", vec![Suggest::color(&["--drop-shadow-color", "--color"]), Suggest::default().keys(&["--drop-shadow"])]);

    r.functional(
        "backdrop-opacity",
        Functional::template(
            BACKDROP_FILTER_PROPERTIES,
            &[
                ("--tw-backdrop-opacity", "opacity({value})"),
                ("-webkit-backdrop-filter", BACKDROP_FILTER_VALUE),
                ("backdrop-filter", BACKDROP_FILTER_VALUE),
            ],
        )
        .keys(&["--backdrop-opacity", "--opacity"])
        .bare_kind(BareValue::QuarterPercent),
    );
    r.suggest("backdrop-opacity", vec![Suggest::values(&STEPS_OF_5).keys(&["--backdrop-opacity", "--opacity"])]);
}
