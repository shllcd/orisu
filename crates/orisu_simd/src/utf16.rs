use crate::bytes::{find_non_ascii, is_ascii};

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
        let bytes = text.as_bytes();
        let len_utf8 = bytes.len() as u32;
        if is_ascii(bytes) {
            return Self { rows: Vec::new(), len_utf8, len_utf16: len_utf8 };
        }
        let mut rows: Vec<Utf16Row> = Vec::new();
        let mut excess = 0u32;
        let mut at = 0;
        while let Some(start) = find_non_ascii(bytes, at) {
            let ch = text[start..].chars().next().expect("a non-ASCII byte starts a char");
            let width = ch.len_utf8();
            let utf16_width = ch.len_utf16() as u32;
            let end = (start + width) as u32;
            match rows.last_mut() {
                Some(row) if row.width as usize == width && row.end == start as u32 => row.end = end,
                _ => rows.push(Utf16Row { start: start as u32, end, width: width as u8, excess_before: excess }),
            }
            excess += width as u32 - utf16_width;
            at = start + width;
        }
        Self { rows, len_utf8, len_utf16: len_utf8 - excess }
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
