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
use orisu_compiler::extension::Extension;
use orisu_registry::utilities::{Registrar, Utilities};
use orisu_registry::variants::Variants;
use orisu_theme::Theme;

pub use owned::OwnedCompiler;

const BANNER: &str = "! tailwindcss v4.3.5 | MIT License | https://tailwindcss.com ";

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

    fn resolve_theme(&self, ds: &Session<'_, 'a>, path: &str) -> Option<&'a str> {
        theme_fn::resolve(ds, path)
    }
}
