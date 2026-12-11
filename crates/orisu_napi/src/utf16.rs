use orisu_ast::bytes::Utf16Index;

/// Converts UTF-8 byte indexes of `input` to UTF-16 code-unit indexes.
#[derive(Clone)]
pub struct IndexConverter {
    index: Utf16Index,
}

impl IndexConverter {
    pub fn new(input: &str) -> Self {
        Self { index: Utf16Index::new(input) }
    }

    pub fn get(&mut self, pos: usize) -> i64 {
        self.index.utf16_offset(pos) as i64
    }
}
