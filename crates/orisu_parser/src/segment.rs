// Portions ported from Tailwind CSS (https://github.com/tailwindlabs/tailwindcss),
// MIT License, Copyright (c) Tailwind Labs, Inc.

use orisu_ast::bytes::{ByteTable, string_end};
use smallvec::SmallVec;

pub type Segments<'a> = SmallVec<[&'a str; 8]>;

/// The characters that make a separator part of a nested value rather than a split point.
static NESTING: ByteTable = ByteTable::new(b"\\'\"([{");

pub fn segment(input: &str, separator: u8) -> Segments<'_> {
    let bytes = input.as_bytes();
    let mut parts = Segments::new();
    let mut last = 0;
    if bytes.len() < 16 {
        for (idx, &byte) in bytes.iter().enumerate() {
            if byte == separator {
                parts.push(&input[last..idx]);
                last = idx + 1;
            } else if NESTING.has(byte) {
                return segment_nested(input, separator);
            }
        }
        parts.push(&input[last..]);
        return parts;
    }
    let mut from = 0;
    while let Some(idx) = NESTING.find_any(separator, bytes, from) {
        if bytes[idx] == separator {
            parts.push(&input[last..idx]);
            last = idx + 1;
            from = last;
        } else {
            return segment_nested(input, separator);
        }
    }
    parts.push(&input[last..]);
    parts
}

fn segment_nested(input: &str, separator: u8) -> Segments<'_> {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut stack: SmallVec<[u8; 16]> = SmallVec::new();
    let mut parts = Segments::new();
    let mut last = 0;
    let mut idx = 0;
    while idx < len {
        let ch = bytes[idx];
        if stack.is_empty() && ch == separator {
            parts.push(&input[last..idx]);
            last = idx + 1;
            idx += 1;
            continue;
        }
        match ch {
            b'\\' => idx += 1,
            b'\'' | b'"' => idx = string_end(bytes, idx).unwrap_or(len),
            b'(' => stack.push(b')'),
            b'[' => stack.push(b']'),
            b'{' => stack.push(b'}'),
            b')' | b']' | b'}' if stack.last() == Some(&ch) => {
                stack.pop();
            }
            _ => {}
        }
        idx += 1;
    }
    parts.push(&input[last.min(len)..]);
    parts
}

pub fn is_valid_arbitrary(input: &str) -> bool {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut stack: SmallVec<[u8; 16]> = SmallVec::new();
    let mut idx = 0;
    while idx < len {
        let ch = bytes[idx];
        match ch {
            b'\\' => idx += 1,
            b'\'' | b'"' => idx = string_end(bytes, idx).unwrap_or(len),
            b'(' => stack.push(b')'),
            b'[' => stack.push(b']'),
            b')' | b']' | b'}' => {
                if stack.is_empty() {
                    return false;
                }
                if stack.last() == Some(&ch) {
                    stack.pop();
                } else if ch != b'}' {
                    return false;
                }
            }
            b';' if stack.is_empty() => return false,
            _ => {}
        }
        idx += 1;
    }
    stack.is_empty()
}
