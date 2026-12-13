mod owned;
mod utilities;
mod variants;

pub use owned::OwnedCompiler;

use orisu_allocator::Allocator;
use orisu_compiler::design_system::Session;
use orisu_compiler::extension::Extension;
use orisu_registry::utilities::{Registrar, Utilities};
use orisu_registry::variants::Variants;
use orisu_theme::Theme;

/// The UnoCSS preset-wind4 compatibility preset: a starter set of utilities and variants
/// registered declaratively on the generic engine.
pub struct UnoCss;

impl<'a> Extension<'a> for UnoCss {
    fn banner(&self) -> &'a str {
        ""
    }

    fn stylesheet(&self, uri: &str) -> Option<&'static str> {
        match uri {
            "uno.css" | "@unocss/preset-wind4" => Some("@unocss utilities;\n"),
            _ => None,
        }
    }

    fn register_utilities(&self, utilities: &mut Utilities<'a>, theme: &Theme<'a>, alloc: &'a Allocator) {
        utilities::register(&mut Registrar { utilities, theme, alloc });
    }

    fn register_variants(&self, variants: &mut Variants<'a>, theme: &Theme<'a>, alloc: &'a Allocator) {
        variants::register(variants, theme, alloc);
    }

    fn utilities_marker(&self) -> Option<(&'a str, &'a str)> {
        Some(("@unocss", "utilities"))
    }

    fn resolve_theme(&self, _ds: &Session<'_, 'a>, _path: &str) -> Option<&'a str> {
        None
    }
}
