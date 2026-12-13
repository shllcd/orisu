use orisu_registry::utilities::{BareValue, DefaultValue, Functional, Registrar, Spacing};

const PLAIN: Spacing = Spacing { supports_negative: false, supports_fractions: false };
const NEG: Spacing = Spacing { supports_negative: true, supports_fractions: false };
const NEG_FRAC: Spacing = Spacing { supports_negative: true, supports_fractions: true };
const FRAC: Spacing = Spacing { supports_negative: false, supports_fractions: true };

const DISPLAY: [(&str, &str); 10] = [
    ("block", "block"),
    ("inline-block", "inline-block"),
    ("inline", "inline"),
    ("flex", "flex"),
    ("inline-flex", "inline-flex"),
    ("table", "table"),
    ("grid", "grid"),
    ("inline-grid", "inline-grid"),
    ("contents", "contents"),
    ("hidden", "none"),
];

const POSITIONS: [&str; 5] = ["static", "fixed", "absolute", "relative", "sticky"];

const FONT_WEIGHTS: [(&str, &str); 9] = [
    ("thin", "100"),
    ("extralight", "200"),
    ("light", "300"),
    ("normal", "400"),
    ("medium", "500"),
    ("semibold", "600"),
    ("bold", "700"),
    ("extrabold", "800"),
    ("black", "900"),
];

pub(super) fn register(r: &mut Registrar<'_, '_>) {
    for (name, value) in DISPLAY {
        r.static_decls(name, &[("display", value)]);
    }
    for name in POSITIONS {
        r.static_decls(name, &[("position", name)]);
    }

    // Spacing-backed box utilities.
    for (name, property) in [
        ("p", "padding"),
        ("pt", "padding-top"),
        ("pr", "padding-right"),
        ("pb", "padding-bottom"),
        ("pl", "padding-left"),
        ("px", "padding-inline"),
        ("py", "padding-block"),
    ] {
        r.spacing_decl(name, &["--spacing"], PLAIN, property);
    }
    for (name, property) in [
        ("m", "margin"),
        ("mt", "margin-top"),
        ("mr", "margin-right"),
        ("mb", "margin-bottom"),
        ("ml", "margin-left"),
        ("mx", "margin-inline"),
        ("my", "margin-block"),
    ] {
        r.spacing_decl(name, &["--spacing"], NEG, property);
    }
    r.spacing_decl("gap", &["--spacing"], PLAIN, "gap");
    r.spacing_decl("gap-x", &["--spacing"], PLAIN, "column-gap");
    r.spacing_decl("gap-y", &["--spacing"], PLAIN, "row-gap");

    for (name, property) in [("inset", "inset"), ("top", "top"), ("right", "right"), ("bottom", "bottom"), ("left", "left")] {
        r.spacing_decl(name, &["--spacing"], NEG_FRAC, property);
    }
    r.spacing_decl("inset-x", &["--spacing"], NEG_FRAC, "inset-inline");
    r.spacing_decl("inset-y", &["--spacing"], NEG_FRAC, "inset-block");

    r.spacing_decl("w", &["--width", "--spacing"], FRAC, "width");
    r.spacing_decl("h", &["--height", "--spacing"], FRAC, "height");
    r.spacing_template("size", &["--spacing"], FRAC, &[], &[("width", "{value}"), ("height", "{value}")], |desc| desc);
    r.static_decls("w-auto", &[("width", "auto")]);
    r.static_decls("h-auto", &[("height", "auto")]);
    r.static_decls("w-full", &[("width", "100%")]);
    r.static_decls("h-full", &[("height", "100%")]);
    r.static_decls("size-full", &[("width", "100%"), ("height", "100%")]);

    // Colors resolve through the `--color-*` theme namespace, as in preset-wind4.
    r.color_decl("bg", &["--color"], "background-color");
    r.color_decl("text", &["--color"], "color");
    r.color_decl("border", &["--color"], "border-color");
    r.color_decl("accent", &["--color"], "accent-color");
    r.color_decl("caret", &["--color"], "caret-color");

    for (name, value) in FONT_WEIGHTS {
        r.static_decls(&format!("font-{name}"), &[("font-weight", value)]);
    }

    r.functional(
        "rounded",
        Functional::decl("border-radius")
            .keys(&["--radius"])
            .statics(&[("none", &[("border-radius", "0")]), ("full", &[("border-radius", "calc(infinity * 1px)")])])
            .bare_kind(BareValue::Px),
    );
    r.functional("opacity", Functional::decl("opacity").keys(&["--opacity"]).bare_kind(BareValue::QuarterPercent));

    r.static_decls("flex-row", &[("flex-direction", "row")]);
    r.static_decls("flex-col", &[("flex-direction", "column")]);
    r.static_decls("flex-wrap", &[("flex-wrap", "wrap")]);
    r.static_decls("flex-nowrap", &[("flex-wrap", "nowrap")]);
    r.functional("shrink", Functional::decl("flex-shrink").default_value(DefaultValue::Value("1")).bare_kind(BareValue::Integer));
    r.functional("grow", Functional::decl("flex-grow").default_value(DefaultValue::Value("1")).bare_kind(BareValue::Integer));

    for (name, value) in
        [("center", "center"), ("start", "flex-start"), ("end", "flex-end"), ("baseline", "baseline"), ("stretch", "stretch")]
    {
        r.static_decls(&format!("items-{name}"), &[("align-items", value)]);
    }
    for (name, value) in
        [("center", "center"), ("start", "flex-start"), ("end", "flex-end"), ("between", "space-between"), ("around", "space-around")]
    {
        r.static_decls(&format!("justify-{name}"), &[("justify-content", value)]);
    }
}
