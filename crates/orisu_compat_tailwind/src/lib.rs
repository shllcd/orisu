// Portions ported from Tailwind CSS (https://github.com/tailwindlabs/tailwindcss),
// MIT License, Copyright (c) Tailwind Labs, Inc.

mod legacy;
mod owned;
mod property_order;
pub mod resolve;
pub mod stylesheets;
mod theme_fn;
mod utilities;
mod variants;

use orisu_allocator::Allocator;
use orisu_compiler::design_system::Session;
use orisu_compiler::extension::{DiagnosticHint, Extension};
use orisu_registry::utilities::{Registrar, Utilities};
use orisu_registry::variants::Variants;
use orisu_theme::{IgnoredKeys, Theme};

pub use owned::OwnedCompiler;

const BANNER: &str = "! tailwindcss v4.3.5 | MIT License | https://tailwindcss.com ";

const IGNORED_THEME_KEYS: IgnoredKeys = &[
    ("--font", &["--font-weight", "--font-size"]),
    ("--inset", &["--inset-shadow", "--inset-ring"]),
    (
        "--text",
        &[
            "--text-color",
            "--text-decoration-color",
            "--text-decoration-thickness",
            "--text-indent",
            "--text-shadow",
            "--text-underline-offset",
        ],
    ),
    ("--grid-column", &["--grid-column-start", "--grid-column-end"]),
    ("--grid-row", &["--grid-row-start", "--grid-row-end"]),
];

/// Tailwind CSS 4.3.5 on top of the orisu compiler.
pub struct Tailwind;

impl<'a> Extension<'a> for Tailwind {
    fn banner(&self) -> &'a str {
        BANNER
    }

    fn stylesheet(&self, uri: &str) -> Option<&'static str> {
        stylesheets::builtin(uri)
    }

    fn register_utilities(&self, utilities: &mut Utilities<'a>, theme: &Theme<'a>, alloc: &'a Allocator) {
        utilities::register(utilities, theme, alloc);
        legacy::register(&mut Registrar { utilities, theme, alloc });
    }

    fn register_variants(&self, variants: &mut Variants<'a>, theme: &Theme<'a>, alloc: &'a Allocator) {
        variants::register(variants, theme, alloc);
    }

    fn property_order(&self, property: &str) -> Option<u16> {
        property_order::property_order(property)
    }

    fn utilities_marker(&self) -> Option<(&'a str, &'a str)> {
        Some(("@tailwind", "utilities"))
    }

    fn reject_directive(&self, name: &str, id: &str) -> Option<&'a str> {
        match (name, id) {
            ("@plugin" | "@config", "@tailwindcss/typography") => Some(" Import `orisu/presets/tailwind-typography.css` instead."),
            ("@plugin" | "@config", "@tailwindcss/forms") => Some(" Import `orisu/presets/tailwind-forms.css` instead."),
            ("@plugin" | "@config", _) => Some(""),
            _ => None,
        }
    }

    fn ignored_theme_keys(&self) -> IgnoredKeys {
        IGNORED_THEME_KEYS
    }

    fn variable_property<'p>(&self, property: &'p str) -> Option<&'p str> {
        let name = property.strip_prefix("--tw-")?;
        Some(match property {
            "--tw-duration" => "transition-duration",
            "--tw-ease" => "transition-timing-function",
            "--tw-leading" => "line-height",
            "--tw-tracking" => "letter-spacing",
            _ => name,
        })
    }

    fn diagnostic_hint(&self, hint: DiagnosticHint) -> &'a str {
        match hint {
            DiagnosticHint::ExplicitlyDisabled => {
                ": https://tailwindcss.com/docs/detecting-classes-in-source-files#explicitly-excluding-classes"
            }
            DiagnosticHint::UnknownUtility => {
                ". Are you using CSS modules or similar and missing `@reference`? https://tailwindcss.com/docs/functions-and-directives#reference-directive"
            }
        }
    }

    fn resolve_theme(&self, ds: &Session<'_, 'a>, path: &str) -> Option<&'a str> {
        theme_fn::resolve(ds, path)
    }
}
