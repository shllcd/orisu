use orisu_allocator::{AllocExt, Allocator};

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

    #[inline]
    pub fn skip(&self, haystack: &[u8], mut from: usize) -> usize {
        while from < haystack.len() && self.has(haystack[from]) {
            from += 1;
        }
        from
    }
}

#[inline]
fn is_js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{FEFF}'
}

/// `String.prototype.trim` semantics with an ASCII fast path.
#[inline]
pub fn trim(s: &str) -> &str {
    let b = s.as_bytes();
    let mut start = 0;
    let mut end = b.len();
    while start < end && matches!(b[start], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        start += 1;
    }
    while end > start && matches!(b[end - 1], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        end -= 1;
    }
    let s = &s[start..end];
    let b = s.as_bytes();
    if b.first().is_some_and(|&c| c >= 0x80) || b.last().is_some_and(|&c| c >= 0x80) { s.trim_matches(is_js_space) } else { s }
}

/// CSS whitespace: space, tab, line feed, carriage return and form feed.
pub static CSS_WS: ByteTable = ByteTable::new(b" \t\n\r\x0c");

/// What Tailwind's CSS and attribute-selector parsers skip as whitespace: CSS whitespace without form feed.
pub static WS_WITHOUT_FORM_FEED: ByteTable = ByteTable::new(b" \t\n\r");

/// Offset of the first byte equal to any of the four needles, as in swc_next_simd::memchr::memchr4.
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
    haystack[pos..].iter().position(|b| needles.contains(b))
}

/// Index of the quote closing the one at `open`; a backslash escapes the byte after it.
pub fn string_end(bytes: &[u8], open: usize) -> Option<usize> {
    let quote = bytes[open];
    let mut i = open + 1;
    while let Some(at) = memchr4(quote, b'\\', quote, quote, &bytes[i.min(bytes.len())..]) {
        i += at;
        if bytes[i] == quote {
            return Some(i);
        }
        i += 2;
    }
    None
}

/// Index of the `)` or `]` closing the bracket at `open`. Only that bracket pair nests; quotes and escapes are
/// plain bytes, as in Tailwind's selector parser.
pub fn matching_close(bytes: &[u8], open: usize) -> Option<usize> {
    let open_byte = bytes[open];
    let close_byte = if open_byte == b'(' { b')' } else { b']' };
    let mut nesting = 0usize;
    for (i, &b) in bytes.iter().enumerate().skip(open + 1) {
        if b == open_byte {
            nesting += 1;
        } else if b == close_byte {
            if nesting == 0 {
                return Some(i);
            }
            nesting -= 1;
        }
    }
    None
}

/// Copies `input` into `alloc` with every `\r\n` replaced by `\n`.
pub fn normalize_newlines<'a>(input: &str, alloc: &'a Allocator) -> &'a str {
    if input.contains("\r\n") { alloc.str(&input.replace("\r\n", "\n")) } else { alloc.str(input) }
}

#[derive(Clone)]
struct Utf16Row {
    start: u32,
    end: u32,
    width: u8,
    excess_before: u32,
}

impl Utf16Row {
    fn utf16_width(&self) -> u32 {
        if self.width == 4 { 2 } else { 1 }
    }

    fn chars(&self) -> u32 {
        (self.end - self.start) / u32::from(self.width)
    }

    fn utf16_start(&self) -> u32 {
        self.start - self.excess_before
    }

    fn excess_after(&self) -> u32 {
        self.excess_before + (self.end - self.start) - self.chars() * self.utf16_width()
    }
}

/// UTF-8 byte offset ↔ UTF-16 code-unit offset for one text, following the position-run scheme of swc_next_ecma_ast::ffi2: only runs of adjacent non-ASCII chars of equal UTF-8 width are stored, ASCII stretches are the identity plus the accumulated excess.
#[derive(Clone)]
pub struct Utf16Index {
    rows: Vec<Utf16Row>,
    len_utf8: u32,
    len_utf16: u32,
}

impl Utf16Index {
    pub fn new(text: &str) -> Self {
        if text.is_ascii() {
            let len = text.len() as u32;
            return Self { rows: Vec::new(), len_utf8: len, len_utf16: len };
        }
        let mut rows: Vec<Utf16Row> = Vec::new();
        let mut utf16: u32 = 0;
        for (i, c) in text.char_indices() {
            let width = c.len_utf8();
            if width > 1 {
                let start = i as u32;
                let end = start + width as u32;
                match rows.last_mut() {
                    Some(row) if row.width as usize == width && row.end == start => row.end = end,
                    _ => rows.push(Utf16Row { start, end, width: width as u8, excess_before: start - utf16 }),
                }
            }
            utf16 += c.len_utf16() as u32;
        }
        Self { rows, len_utf8: text.len() as u32, len_utf16: utf16 }
    }

    pub fn utf16_offset(&self, utf8_pos: usize) -> usize {
        let pos = (utf8_pos as u32).min(self.len_utf8);
        let idx = self.rows.partition_point(|r| r.start <= pos);
        if idx == 0 {
            return pos as usize;
        }
        let row = &self.rows[idx - 1];
        if pos < row.end {
            let chars = (pos - row.start) / u32::from(row.width);
            (row.utf16_start() + chars * row.utf16_width()) as usize
        } else {
            (pos - row.excess_after()) as usize
        }
    }

    pub fn utf8_offset(&self, utf16_pos: usize) -> usize {
        let pos = (utf16_pos as u32).min(self.len_utf16);
        let idx = self.rows.partition_point(|r| r.utf16_start() <= pos);
        if idx == 0 {
            return pos as usize;
        }
        let row = &self.rows[idx - 1];
        let start16 = row.utf16_start();
        if pos < start16 + row.chars() * row.utf16_width() {
            (row.start + (pos - start16) / row.utf16_width() * u32::from(row.width)) as usize
        } else {
            (pos + row.excess_after()) as usize
        }
    }
}
