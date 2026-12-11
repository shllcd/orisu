//! Two arenas back every orisu tree. `'perm` data (theme, registry, compiled rules) lives as long as the
//! design system; `'frame` data lives for one build. Both are bump arenas; the lifetimes keep them apart.

mod hash_map;
mod vec;

pub use bumpalo::Bump as Allocator;
pub use bumpalo::collections::String as ArenaString;
pub use hash_map::HashMap;
pub use vec::Vec;

pub trait AllocExt {
    fn str<'a>(&'a self, s: &str) -> &'a str;
    fn concat<'a>(&'a self, parts: &[&str]) -> &'a str;
}

pub trait CloneIn<'a>: Sized {
    type Cloned;

    fn clone_in(&self, allocator: &'a Allocator) -> Self::Cloned;
}

macro_rules! impl_clone_in_trivial {
    ($($ty:ty),* $(,)?) => {
        $(
            impl<'a> CloneIn<'a> for $ty {
                type Cloned = Self;

                fn clone_in(&self, _: &'a Allocator) -> Self {
                    *self
                }
            }
        )*
    };
}

impl_clone_in_trivial!(bool, u8, u16, u32, u64, usize, i32, i64, f64, char);

impl<'a> CloneIn<'a> for &str {
    type Cloned = &'a str;

    fn clone_in(&self, allocator: &'a Allocator) -> &'a str {
        allocator.alloc_str(self)
    }
}

impl<'a> CloneIn<'a> for String {
    type Cloned = &'a str;

    fn clone_in(&self, allocator: &'a Allocator) -> &'a str {
        allocator.alloc_str(self)
    }
}

impl<'a> CloneIn<'a> for &[u8] {
    type Cloned = &'a [u8];

    fn clone_in(&self, allocator: &'a Allocator) -> &'a [u8] {
        allocator.alloc_slice_copy(self)
    }
}

impl<'a, T, C> CloneIn<'a> for Option<T>
where
    T: CloneIn<'a, Cloned = C>,
{
    type Cloned = Option<C>;

    fn clone_in(&self, allocator: &'a Allocator) -> Option<C> {
        self.as_ref().map(|it| it.clone_in(allocator))
    }
}

impl<'a, 'src, T, C: 'a> CloneIn<'a> for Vec<'src, T>
where
    T: CloneIn<'a, Cloned = C>,
{
    type Cloned = Vec<'a, C>;

    fn clone_in(&self, allocator: &'a Allocator) -> Vec<'a, C> {
        Vec::from_iter_in(self.iter().map(|item| item.clone_in(allocator)), allocator)
    }
}

pub trait FromIn<'a, T>: Sized {
    fn from_in(value: T, allocator: &'a Allocator) -> Self;
}

pub trait IntoIn<'a, T>: Sized {
    fn into_in(self, allocator: &'a Allocator) -> T;
}

impl<'a, T> FromIn<'a, T> for T {
    #[inline]
    fn from_in(value: T, _: &'a Allocator) -> Self {
        value
    }
}

impl<'a, T, U> IntoIn<'a, U> for T
where
    U: FromIn<'a, T>,
{
    #[inline]
    fn into_in(self, allocator: &'a Allocator) -> U {
        U::from_in(self, allocator)
    }
}

impl<'a> FromIn<'a, String> for &'a str {
    #[inline]
    fn from_in(value: String, allocator: &'a Allocator) -> Self {
        allocator.alloc_str(&value)
    }
}

impl AllocExt for Allocator {
    #[inline]
    fn str<'a>(&'a self, s: &str) -> &'a str {
        if s.is_empty() { "" } else { self.alloc_str(s) }
    }

    fn concat<'a>(&'a self, parts: &[&str]) -> &'a str {
        let len = parts.iter().map(|p| p.len()).sum();
        let mut out = ArenaString::with_capacity_in(len, self);
        for p in parts {
            out.push_str(p);
        }
        out.into_bump_str()
    }
}

#[macro_export]
macro_rules! afmt {
    ($alloc:expr, $($arg:tt)*) => {{
        use std::fmt::Write as _;
        let mut s = $crate::ArenaString::new_in($alloc);
        let _ = write!(s, $($arg)*);
        s.into_bump_str()
    }};
}
