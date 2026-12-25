#[repr(C, align(64))]
pub struct ByteTable {
    contains: [bool; 256],
    low: [u8; 16],
    non_ascii: bool,
}

const HIGH_BITS: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 0, 0, 0, 0, 0, 0, 0, 0];

impl ByteTable {
    pub const fn new(bytes: &[u8]) -> Self {
        let mut contains = [false; 256];
        let mut low = [0u8; 16];
        let mut non_ascii = false;
        let mut i = 0;
        while i < bytes.len() {
            let b = bytes[i];
            contains[b as usize] = true;
            low[(b & 15) as usize] |= 1 << (b >> 4);
            non_ascii |= !b.is_ascii();
            i += 1;
        }
        Self { contains, low, non_ascii }
    }

    #[inline(always)]
    pub const fn has(&self, b: u8) -> bool {
        self.contains[b as usize]
    }

    #[inline]
    pub fn find(&self, haystack: &[u8], from: usize) -> Option<usize> {
        let len = haystack.len();
        let mut pos = from.min(len);
        if self.non_ascii {
            return haystack[pos..].iter().position(|&b| self.has(b)).map(|i| i + pos);
        }
        #[cfg(all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"))]
        {
            use std::arch::aarch64::*;
            // SAFETY: NEON is enabled by the target feature; loads stay within `haystack` via the chunk bound.
            unsafe {
                let low = vld1q_u8(self.low.as_ptr());
                let high = vld1q_u8(HIGH_BITS.as_ptr());
                let lo_mask = vdupq_n_u8(15);
                while pos + 16 <= len {
                    let chunk = vld1q_u8(haystack.as_ptr().add(pos));
                    let mask = vandq_u8(vqtbl1q_u8(low, vandq_u8(chunk, lo_mask)), vqtbl1q_u8(high, vshrq_n_u8::<4>(chunk)));
                    if vmaxvq_u8(mask) != 0 {
                        let lanes: [u8; 16] = std::mem::transmute(mask);
                        return Some(pos + lanes.iter().position(|&b| b != 0)?);
                    }
                    pos += 16;
                }
            }
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            use std::arch::wasm32::*;
            // SAFETY: simd128 is enabled by the target feature; loads stay within `haystack` via the chunk bound.
            unsafe {
                let low = v128_load(self.low.as_ptr());
                let high = v128_load(HIGH_BITS.as_ptr());
                let lo_mask = i8x16_splat(15);
                while pos + 16 <= len {
                    let chunk = v128_load(haystack.as_ptr().add(pos));
                    let mask = i8x16_and(i8x16_swizzle(low, i8x16_and(chunk, lo_mask)), i8x16_swizzle(high, i8x16_shr(chunk, 4)));
                    if i8x16_any_true(mask) {
                        let mut lanes = [0u8; 16];
                        v128_store(lanes.as_mut_ptr(), mask);
                        return Some(pos + lanes.iter().position(|&b| b != 0)?);
                    }
                    pos += 16;
                }
            }
        }
        haystack[pos..].iter().position(|&b| self.has(b)).map(|i| i + pos)
    }

    /// The first byte at or after `from` that is in the table or equals `byte`.
    #[inline(always)]
    pub fn find_any(&self, byte: u8, haystack: &[u8], from: usize) -> Option<usize> {
        let len = haystack.len();
        let mut pos = from.min(len);
        if self.non_ascii {
            return haystack[pos..].iter().position(|&b| b == byte || self.has(b)).map(|i| i + pos);
        }
        #[cfg(all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"))]
        {
            use std::arch::aarch64::*;
            // SAFETY: NEON is enabled by the target feature; loads stay within `haystack` via the chunk bound.
            unsafe {
                let low = vld1q_u8(self.low.as_ptr());
                let high = vld1q_u8(HIGH_BITS.as_ptr());
                let lo_mask = vdupq_n_u8(15);
                let needle = vdupq_n_u8(byte);
                while pos + 16 <= len {
                    let chunk = vld1q_u8(haystack.as_ptr().add(pos));
                    let table = vandq_u8(vqtbl1q_u8(low, vandq_u8(chunk, lo_mask)), vqtbl1q_u8(high, vshrq_n_u8::<4>(chunk)));
                    let mask = vorrq_u8(table, vceqq_u8(chunk, needle));
                    if vmaxvq_u8(mask) != 0 {
                        let lanes: [u8; 16] = std::mem::transmute(mask);
                        return Some(pos + lanes.iter().position(|&b| b != 0)?);
                    }
                    pos += 16;
                }
            }
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            use std::arch::wasm32::*;
            // SAFETY: simd128 is enabled by the target feature; loads stay within `haystack` via the chunk bound.
            unsafe {
                let low = v128_load(self.low.as_ptr());
                let high = v128_load(HIGH_BITS.as_ptr());
                let lo_mask = i8x16_splat(15);
                let needle = u8x16_splat(byte);
                while pos + 16 <= len {
                    let chunk = v128_load(haystack.as_ptr().add(pos));
                    let table = i8x16_and(i8x16_swizzle(low, i8x16_and(chunk, lo_mask)), i8x16_swizzle(high, i8x16_shr(chunk, 4)));
                    let mask = i8x16_or(table, u8x16_eq(chunk, needle));
                    if i8x16_any_true(mask) {
                        let mut lanes = [0u8; 16];
                        v128_store(lanes.as_mut_ptr(), mask);
                        return Some(pos + lanes.iter().position(|&b| b != 0)?);
                    }
                    pos += 16;
                }
            }
        }
        haystack[pos..].iter().position(|&b| b == byte || self.has(b)).map(|i| i + pos)
    }

    #[inline]
    pub fn skip(&self, haystack: &[u8], mut from: usize) -> usize {
        while from < haystack.len() && self.has(haystack[from]) {
            from += 1;
        }
        from
    }
}

/// The first byte at or after `from` equal to `byte`.
#[inline]
pub fn find_byte(byte: u8, haystack: &[u8], from: usize) -> Option<usize> {
    let len = haystack.len();
    let mut pos = from.min(len);
    #[cfg(all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"))]
    {
        use std::arch::aarch64::*;
        // SAFETY: NEON is enabled by the target feature; loads stay within `haystack` via the chunk bound.
        unsafe {
            let needle = vdupq_n_u8(byte);
            while pos + 16 <= len {
                let chunk = vld1q_u8(haystack.as_ptr().add(pos));
                let mask = vceqq_u8(chunk, needle);
                if vmaxvq_u8(mask) != 0 {
                    let lanes: [u8; 16] = std::mem::transmute(mask);
                    return Some(pos + lanes.iter().position(|&b| b != 0)?);
                }
                pos += 16;
            }
        }
    }
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    {
        use std::arch::wasm32::*;
        // SAFETY: simd128 is enabled by the target feature; loads stay within `haystack` via the chunk bound.
        unsafe {
            let needle = u8x16_splat(byte);
            while pos + 16 <= len {
                let chunk = v128_load(haystack.as_ptr().add(pos));
                let mask = u8x16_eq(chunk, needle);
                if i8x16_any_true(mask) {
                    let mut lanes = [0u8; 16];
                    v128_store(lanes.as_mut_ptr(), mask);
                    return Some(pos + lanes.iter().position(|&b| b != 0)?);
                }
                pos += 16;
            }
        }
    }
    haystack[pos..].iter().position(|&b| b == byte).map(|i| i + pos)
}

/// Offset of the first byte equal to any of the four needles.
#[inline]
pub fn memchr4(n1: u8, n2: u8, n3: u8, n4: u8, haystack: &[u8]) -> Option<usize> {
    let needles = [n1, n2, n3, n4];
    let mut pos = 0usize;
    #[cfg(all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"))]
    {
        use std::arch::aarch64::*;
        // SAFETY: NEON is enabled by the target feature; loads stay within `haystack` via the chunk bound.
        unsafe {
            let v1 = vdupq_n_u8(n1);
            let v2 = vdupq_n_u8(n2);
            let v3 = vdupq_n_u8(n3);
            let v4 = vdupq_n_u8(n4);
            while pos + 16 <= haystack.len() {
                let chunk = vld1q_u8(haystack.as_ptr().add(pos));
                let mask = vorrq_u8(vorrq_u8(vceqq_u8(chunk, v1), vceqq_u8(chunk, v2)), vorrq_u8(vceqq_u8(chunk, v3), vceqq_u8(chunk, v4)));
                if vmaxvq_u8(mask) != 0 {
                    let lanes: [u8; 16] = std::mem::transmute(mask);
                    return Some(pos + lanes.iter().position(|&b| b != 0)?);
                }
                pos += 16;
            }
        }
    }
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    {
        use std::arch::wasm32::*;
        // SAFETY: simd128 is enabled by the target feature; loads stay within `haystack` via the chunk bound.
        unsafe {
            let v1 = u8x16_splat(n1);
            let v2 = u8x16_splat(n2);
            let v3 = u8x16_splat(n3);
            let v4 = u8x16_splat(n4);
            while pos + 16 <= haystack.len() {
                let chunk = v128_load(haystack.as_ptr().add(pos));
                let mask = i8x16_or(i8x16_or(u8x16_eq(chunk, v1), u8x16_eq(chunk, v2)), i8x16_or(u8x16_eq(chunk, v3), u8x16_eq(chunk, v4)));
                if i8x16_any_true(mask) {
                    let mut lanes = [0u8; 16];
                    v128_store(lanes.as_mut_ptr(), mask);
                    return Some(pos + lanes.iter().position(|&b| b != 0)?);
                }
                pos += 16;
            }
        }
    }
    haystack[pos..].iter().position(|b| needles.contains(b)).map(|i| i + pos)
}

/// Whether every byte is ASCII.
#[inline]
pub fn is_ascii(haystack: &[u8]) -> bool {
    let mut pos = 0;
    #[cfg(all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"))]
    {
        use std::arch::aarch64::*;
        // SAFETY: NEON is enabled by the target feature; loads stay within `haystack` via the chunk bound.
        unsafe {
            while pos + 16 <= haystack.len() {
                if vmaxvq_u8(vld1q_u8(haystack.as_ptr().add(pos))) >= 0x80 {
                    return false;
                }
                pos += 16;
            }
        }
    }
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    {
        use std::arch::wasm32::*;
        // SAFETY: simd128 is enabled by the target feature; loads stay within `haystack` via the chunk bound.
        unsafe {
            while pos + 16 <= haystack.len() {
                if i8x16_any_true(u8x16_ge(v128_load(haystack.as_ptr().add(pos)), u8x16_splat(0x80))) {
                    return false;
                }
                pos += 16;
            }
        }
    }
    haystack[pos..].iter().all(|b| b.is_ascii())
}

/// The first byte at or after `from` that is not ASCII.
#[inline]
pub fn find_non_ascii(haystack: &[u8], from: usize) -> Option<usize> {
    let len = haystack.len();
    let mut pos = from.min(len);
    #[cfg(all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"))]
    {
        use std::arch::aarch64::*;
        // SAFETY: NEON is enabled by the target feature; loads stay within `haystack` via the chunk bound.
        unsafe {
            let threshold = vdupq_n_u8(0x80);
            while pos + 16 <= len {
                let chunk = vld1q_u8(haystack.as_ptr().add(pos));
                let mask = vcgeq_u8(chunk, threshold);
                if vmaxvq_u8(mask) != 0 {
                    let lanes: [u8; 16] = std::mem::transmute(mask);
                    return Some(pos + lanes.iter().position(|&b| b != 0)?);
                }
                pos += 16;
            }
        }
    }
    #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
    {
        use std::arch::wasm32::*;
        // SAFETY: simd128 is enabled by the target feature; loads stay within `haystack` via the chunk bound.
        unsafe {
            let threshold = u8x16_splat(0x80);
            while pos + 16 <= len {
                let chunk = v128_load(haystack.as_ptr().add(pos));
                let mask = u8x16_ge(chunk, threshold);
                if i8x16_any_true(mask) {
                    let mut lanes = [0u8; 16];
                    v128_store(lanes.as_mut_ptr(), mask);
                    return Some(pos + lanes.iter().position(|&b| b != 0)?);
                }
                pos += 16;
            }
        }
    }
    haystack[pos..].iter().position(|&b| !b.is_ascii()).map(|i| i + pos)
}

/// Offset of the first occurrence of `needle` in `haystack`.
#[inline]
pub fn find_subslice(needle: &[u8], haystack: &[u8]) -> Option<usize> {
    let Some((&first, rest)) = needle.split_first() else {
        return Some(0);
    };
    if needle.len() > haystack.len() {
        return None;
    }
    if rest.len() == 1 {
        let second = rest[0];
        #[cfg(all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"))]
        {
            use std::arch::aarch64::*;
            // SAFETY: NEON is enabled by the target feature; loads stay within `haystack` via the chunk bound.
            unsafe {
                let a = vdupq_n_u8(first);
                let b = vdupq_n_u8(second);
                let mut pos = 0;
                while pos + 17 <= haystack.len() {
                    let lo = vld1q_u8(haystack.as_ptr().add(pos));
                    let hi = vld1q_u8(haystack.as_ptr().add(pos + 1));
                    let mask = vandq_u8(vceqq_u8(lo, a), vceqq_u8(hi, b));
                    if vmaxvq_u8(mask) != 0 {
                        let lanes: [u8; 16] = std::mem::transmute(mask);
                        return Some(pos + lanes.iter().position(|&lane| lane != 0)?);
                    }
                    pos += 16;
                }
                return haystack[pos..].windows(2).position(|window| window[0] == first && window[1] == second).map(|at| at + pos);
            }
        }
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        {
            use std::arch::wasm32::*;
            // SAFETY: simd128 is enabled by the target feature; loads stay within `haystack` via the chunk bound.
            unsafe {
                let a = u8x16_splat(first);
                let b = u8x16_splat(second);
                let mut pos = 0;
                while pos + 17 <= haystack.len() {
                    let lo = v128_load(haystack.as_ptr().add(pos));
                    let hi = v128_load(haystack.as_ptr().add(pos + 1));
                    let mask = v128_and(u8x16_eq(lo, a), u8x16_eq(hi, b));
                    if i8x16_any_true(mask) {
                        let mut lanes = [0u8; 16];
                        v128_store(lanes.as_mut_ptr(), mask);
                        return Some(pos + lanes.iter().position(|&lane| lane != 0)?);
                    }
                    pos += 16;
                }
                return haystack[pos..].windows(2).position(|window| window[0] == first && window[1] == second).map(|at| at + pos);
            }
        }
        #[cfg(not(any(
            all(target_arch = "aarch64", target_endian = "little", target_feature = "neon"),
            all(target_arch = "wasm32", target_feature = "simd128")
        )))]
        {
            return haystack.windows(2).position(|window| window[0] == first && window[1] == second);
        }
    }
    let last = haystack.len() - needle.len();
    let mut at = 0;
    while let Some(found) = find_byte(first, &haystack[..=last], at) {
        if &haystack[found + 1..found + needle.len()] == rest {
            return Some(found);
        }
        at = found + 1;
    }
    None
}
