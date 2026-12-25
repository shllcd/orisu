//! Portable kernels for byte tables, byte and substring searches, ASCII checks and UTF-16 offsets.
//!
//! aarch64 uses NEON and wasm32 simd128 uses the 128-bit vectors; other targets, including x86-64 until
//! AVX2/AVX-512 kernels are added, use the scalar paths.

mod bytes;
mod utf16;

pub use bytes::{ByteTable, find_byte, find_non_ascii, find_subslice, is_ascii, memchr4};
pub use utf16::Utf16Index;
