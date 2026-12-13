use orisu_allocator::{AllocExt, Allocator};
use orisu_registry::variants::{Apply, Compounds, Variants, Wrapper};
use orisu_theme::Theme;

pub(super) fn register<'a>(variants: &mut Variants<'a>, theme: &Theme<'a>, alloc: &'a Allocator) {
    variants.static_selectors(alloc, "hover", &["&:hover"]);
    variants.static_selectors(alloc, "focus", &["&:focus"]);
    variants.static_selectors(alloc, "active", &["&:active"]);
    variants.static_selectors(alloc, "disabled", &["&:disabled"]);
    variants.static_selectors(alloc, "dark", &["@media (prefers-color-scheme: dark)"]);

    for (key, value) in theme.namespace("--breakpoint") {
        let Some(key) = key else {
            continue;
        };
        let params = alloc.concat(&["(min-width: ", value, ")"]);
        variants.static_data(key, Compounds::AT_RULES, Apply::Wrap(alloc.alloc_slice_copy(&[Wrapper::AtRule("@media", params)])));
    }
}
