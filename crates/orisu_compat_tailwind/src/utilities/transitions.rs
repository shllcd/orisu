use super::PLAIN;
use orisu_registry::utilities::{BareValue, DefaultValue, Functional, Registrar, Suggest, template_nodes};
use orisu_theme::Inline;

const DEFAULT_TRANSITION_PROPERTY: &str = "color, background-color, border-color, outline-color, text-decoration-color, fill, stroke, --tw-gradient-from, --tw-gradient-via, --tw-gradient-to, opacity, box-shadow, transform, translate, scale, rotate, filter, -webkit-backdrop-filter, backdrop-filter, display, content-visibility, overlay, pointer-events";

const CONTAIN_VALUE: &str = "var(--tw-contain-size, ) var(--tw-contain-layout, ) var(--tw-contain-paint, ) var(--tw-contain-style, )";

const FONT_VARIANT_NUMERIC_VALUE: &str =
    "var(--tw-ordinal, ) var(--tw-slashed-zero, ) var(--tw-numeric-figure, ) var(--tw-numeric-spacing, ) var(--tw-numeric-fraction, )";

const EASE_PROPERTIES: &[(&str, Option<&str>, Option<&str>)] = &[("--tw-ease", None, None)];

const CONTAIN_PROPERTIES: &[(&str, Option<&str>, Option<&str>)] = &[
    ("--tw-contain-size", None, None),
    ("--tw-contain-layout", None, None),
    ("--tw-contain-paint", None, None),
    ("--tw-contain-style", None, None),
];

const FONT_VARIANT_PROPERTIES: &[(&str, Option<&str>, Option<&str>)] = &[
    ("--tw-ordinal", None, None),
    ("--tw-slashed-zero", None, None),
    ("--tw-numeric-figure", None, None),
    ("--tw-numeric-spacing", None, None),
    ("--tw-numeric-fraction", None, None),
];

const DURATION_PROPERTIES: &[(&str, Option<&str>, Option<&str>)] = &[("--tw-duration", None, None)];

const LEADING_DECLS: &[(&str, &str)] = &[("--tw-leading", "{value}"), ("line-height", "{value}")];

pub(super) fn register<'a>(r: &mut Registrar<'a, '_>) {
    let ease = r.theme.resolve(None, &["--default-transition-timing-function"], Inline::AsDeclared).unwrap_or("ease");
    let ease = r.cat(&["var(--tw-ease, ", ease, ")"]);
    let duration = r.theme.resolve(None, &["--default-transition-duration"], Inline::AsDeclared).unwrap_or("0s");
    let duration = r.cat(&["var(--tw-duration, ", duration, ")"]);
    let timed = |property: &'a str| -> [(&'a str, &'a str); 3] {
        [("transition-property", property), ("transition-timing-function", ease), ("transition-duration", duration)]
    };
    let statics = r.statics(&[
        ("none", &[("transition-property", "none")]),
        ("all", &timed("all")),
        (
            "colors",
            &timed(
                "color, background-color, border-color, outline-color, text-decoration-color, fill, stroke, --tw-gradient-from, --tw-gradient-via, --tw-gradient-to",
            ),
        ),
        ("opacity", &timed("opacity")),
        ("shadow", &timed("box-shadow")),
        ("transform", &timed("transform, translate, scale, rotate")),
    ]);
    let transition_decls =
        r.decls(&[("transition-property", "{value}"), ("transition-timing-function", ease), ("transition-duration", duration)]);
    r.functional(
        "transition",
        Functional::template(&[], transition_decls)
            .default_value(DefaultValue::Value(DEFAULT_TRANSITION_PROPERTY))
            .keys(&["--transition-property"])
            .statics(statics),
    );
    r.static_decls("transition-discrete", &[("transition-behavior", "allow-discrete")]);
    r.static_decls("transition-normal", &[("transition-behavior", "normal")]);
    r.functional("delay", Functional::decl("transition-delay").keys(&["--transition-delay"]).bare_kind(BareValue::Ms));
    r.static_template("duration-initial", DURATION_PROPERTIES, &[("--tw-duration", "initial")]);
    r.functional(
        "duration",
        Functional::template(DURATION_PROPERTIES, &[("--tw-duration", "{value}"), ("transition-duration", "{value}")])
            .keys(&["--transition-duration"])
            .bare_kind(BareValue::Ms),
    );
    const TIMES: [&str; 8] = ["75", "100", "150", "200", "300", "500", "700", "1000"];
    r.suggest("delay", vec![Suggest::values(&TIMES).keys(&["--transition-delay"])]);
    r.suggest("duration", vec![Suggest::values(&TIMES).keys(&["--transition-duration"])]);

    r.functional(
        "ease",
        Functional::template(EASE_PROPERTIES, &[("--tw-ease", "{value}"), ("transition-timing-function", "{value}")])
            .keys(&["--ease"])
            .static_nodes(&["initial", "linear"], |cx, key| {
                if key == "initial" {
                    return Some(template_nodes(cx, EASE_PROPERTIES, &[("--tw-ease", "initial")], ""));
                }
                Some(template_nodes(cx, EASE_PROPERTIES, &[("--tw-ease", "linear"), ("transition-timing-function", "linear")], ""))
            }),
    );

    r.static_decls("will-change-auto", &[("will-change", "auto")]);
    r.static_decls("will-change-scroll", &[("will-change", "scroll-position")]);
    r.static_decls("will-change-contents", &[("will-change", "contents")]);
    r.static_decls("will-change-transform", &[("will-change", "transform")]);
    r.functional("will-change", Functional::decl("will-change"));

    r.static_decls("content-none", &[("--tw-content", "none"), ("content", "none")]);
    r.functional(
        "content",
        Functional::template(&[("--tw-content", Some("\"\""), None)], &[("--tw-content", "{value}"), ("content", "var(--tw-content)")])
            .keys(&["--content"]),
    );

    for value in ["none", "content", "strict"] {
        r.static_decls(&format!("contain-{value}"), &[("contain", value)]);
    }
    for (name, var, value) in [
        ("size", "--tw-contain-size", "size"),
        ("inline-size", "--tw-contain-size", "inline-size"),
        ("layout", "--tw-contain-layout", "layout"),
        ("paint", "--tw-contain-paint", "paint"),
        ("style", "--tw-contain-style", "style"),
    ] {
        let decls = r.decls(&[(var, value), ("contain", CONTAIN_VALUE)]);
        r.static_template(&format!("contain-{name}"), CONTAIN_PROPERTIES, decls);
    }
    r.functional("contain", Functional::decl("contain"));

    r.static_decls("forced-color-adjust-none", &[("forced-color-adjust", "none")]);
    r.static_decls("forced-color-adjust-auto", &[("forced-color-adjust", "auto")]);
    r.spacing_template("leading", &["--leading", "--spacing"], PLAIN, &[("--tw-leading", None, None)], LEADING_DECLS, |desc| {
        desc.static_nodes(&["none"], |cx, _| Some(template_nodes(cx, &[("--tw-leading", None, None)], LEADING_DECLS, "1")))
    });
    r.functional(
        "tracking",
        Functional::template(&[("--tw-tracking", None, None)], &[("--tw-tracking", "{value}"), ("letter-spacing", "{value}")])
            .negative()
            .keys(&["--tracking"]),
    );
    r.static_decls("antialiased", &[("-webkit-font-smoothing", "antialiased"), ("-moz-osx-font-smoothing", "grayscale")]);
    r.static_decls("subpixel-antialiased", &[("-webkit-font-smoothing", "auto"), ("-moz-osx-font-smoothing", "auto")]);

    r.static_decls("normal-nums", &[("font-variant-numeric", "normal")]);
    for (name, var) in [
        ("ordinal", "--tw-ordinal"),
        ("slashed-zero", "--tw-slashed-zero"),
        ("lining-nums", "--tw-numeric-figure"),
        ("oldstyle-nums", "--tw-numeric-figure"),
        ("proportional-nums", "--tw-numeric-spacing"),
        ("tabular-nums", "--tw-numeric-spacing"),
        ("diagonal-fractions", "--tw-numeric-fraction"),
        ("stacked-fractions", "--tw-numeric-fraction"),
    ] {
        let decls = r.decls(&[(var, name), ("font-variant-numeric", FONT_VARIANT_NUMERIC_VALUE)]);
        r.static_template(name, FONT_VARIANT_PROPERTIES, decls);
    }
}
