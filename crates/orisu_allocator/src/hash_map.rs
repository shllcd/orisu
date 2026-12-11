use crate::Allocator;
use rustc_hash::FxBuildHasher;
use std::fmt;
use std::mem::ManuallyDrop;
use std::ops::{Deref, DerefMut};

type InnerHashMap<'alloc, K, V, S> = hashbrown::HashMap<K, V, S, &'alloc Allocator>;

pub struct HashMap<'alloc, K, V, S = FxBuildHasher>(ManuallyDrop<InnerHashMap<'alloc, K, V, S>>);

impl<K: fmt::Debug, V: fmt::Debug, S> fmt::Debug for HashMap<'_, K, V, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

impl<'alloc, K, V, S> HashMap<'alloc, K, V, S> {
    const ASSERT_NO_DROP: () = {
        assert!(!std::mem::needs_drop::<K>(), "arena HashMap key must not need Drop");
        assert!(!std::mem::needs_drop::<V>(), "arena HashMap value must not need Drop");
    };

    #[inline]
    pub fn with_hasher_in(hasher: S, allocator: &'alloc Allocator) -> Self {
        let () = Self::ASSERT_NO_DROP;
        Self(ManuallyDrop::new(InnerHashMap::with_hasher_in(hasher, allocator)))
    }

    #[inline]
    pub fn with_capacity_and_hasher_in(capacity: usize, hasher: S, allocator: &'alloc Allocator) -> Self {
        let () = Self::ASSERT_NO_DROP;
        Self(ManuallyDrop::new(InnerHashMap::with_capacity_and_hasher_in(capacity, hasher, allocator)))
    }
}

impl<'alloc, K, V, S: Default> HashMap<'alloc, K, V, S> {
    #[inline]
    pub fn new_in(allocator: &'alloc Allocator) -> Self {
        Self::with_hasher_in(S::default(), allocator)
    }

    #[inline]
    pub fn with_capacity_in(capacity: usize, allocator: &'alloc Allocator) -> Self {
        Self::with_capacity_and_hasher_in(capacity, S::default(), allocator)
    }
}

impl<'alloc, K, V, S> Deref for HashMap<'alloc, K, V, S> {
    type Target = InnerHashMap<'alloc, K, V, S>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<'alloc, K, V, S> DerefMut for HashMap<'alloc, K, V, S> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
