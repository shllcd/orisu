use crate::design_system::Session;
use orisu_allocator::Allocator;
use orisu_registry::utilities::Utilities;
use orisu_registry::variants::Variants;
use orisu_theme::{IgnoredKeys, Theme};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticHint {
    ExplicitlyDisabled,
    UnknownUtility,
}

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

    /// The at-rule marking where generated utilities are inserted, as `(name, params)` with `params` a prefix.
    fn utilities_marker(&self) -> Option<(&'a str, &'a str)> {
        None
    }

    /// `Some(hint)` rejects the directive, with `hint` appended to the diagnostic; `None` leaves it alone.
    fn reject_directive(&self, name: &str, id: &str) -> Option<&'a str> {
        let _ = (name, id);
        None
    }

    fn diagnostic_hint(&self, _hint: DiagnosticHint) -> &'a str {
        ""
    }

    fn ignored_theme_keys(&self) -> IgnoredKeys {
        &[]
    }

    /// For an internal variable declaration, the sibling property holding the same value, if any.
    fn variable_property<'p>(&self, _property: &'p str) -> Option<&'p str> {
        None
    }

    /// `theme(…)` with a dot path such as `colors.red.500 / 50%`.
    fn resolve_theme(&self, ds: &Session<'_, 'a>, path: &str) -> Option<&'a str>;
}
