use crate::design_system::Session;
use orisu_allocator::Allocator;
use orisu_registry::utilities::Utilities;
use orisu_registry::variants::Variants;
use orisu_theme::Theme;

/// A preset: the stylesheets, utilities, variants and theme lookups a design system is built from.
pub trait Extension<'a> {
    fn banner(&self) -> &'a str;

    fn stylesheet(&self, uri: &str) -> Option<&'static str>;

    fn register_utilities(&self, utilities: &mut Utilities<'a>, theme: &Theme<'a>, alloc: &'a Allocator);

    fn register_variants(&self, variants: &mut Variants<'a>, theme: &Theme<'a>, alloc: &'a Allocator) {
        let _ = (variants, theme, alloc);
    }

    fn property_order(&self, property: &str) -> Option<u16> {
        let _ = property;
        None
    }

    /// `theme(…)` with a dot path such as `colors.red.500 / 50%`.
    fn resolve_theme(&self, ds: &Session<'_, 'a>, path: &str) -> Option<&'a str>;
}
