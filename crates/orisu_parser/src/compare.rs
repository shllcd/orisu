// Portions ported from Tailwind CSS (https://github.com/tailwindlabs/tailwindcss),
// MIT License, Copyright (c) Tailwind Labs, Inc.

use crate::infer::match_mantissa;
use std::cmp::Ordering;

fn trim_zeros(s: &[u8]) -> &[u8] {
    let mut start = 0;
    while start + 1 < s.len() && s[start] == b'0' {
        start += 1;
    }
    &s[start..]
}

pub fn compare(a: &str, z: &str) -> Ordering {
    let a = a.as_bytes();
    let z = z.as_bytes();
    let min = a.len().min(z.len());
    let mut i = 0;
    while i < min {
        let ac = a[i];
        let zc = z[i];
        if ac.is_ascii_digit() && zc.is_ascii_digit() {
            let mut a_end = i + 1;
            while a_end < a.len() && a[a_end].is_ascii_digit() {
                a_end += 1;
            }
            let mut z_end = i + 1;
            while z_end < z.len() && z[z_end].is_ascii_digit() {
                z_end += 1;
            }
            let an = &a[i..a_end];
            let zn = &z[i..z_end];
            let (an, zn) = (trim_zeros(an), trim_zeros(zn));
            match an.len().cmp(&zn.len()).then_with(|| an.cmp(zn)) {
                Ordering::Equal => {}
                other => return other,
            }
            let an = &a[i..a_end];
            let zn = &z[i..z_end];
            match an.cmp(zn) {
                Ordering::Equal => {}
                other => return other,
            }
            i += 1;
            continue;
        }
        if ac != zc {
            return ac.cmp(&zc);
        }
        i += 1;
    }
    a.len().cmp(&z.len())
}

/// `parseFloat`: the longest numeric prefix after leading whitespace.
fn parse_float(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let bytes = s.as_bytes();
    let digits = |mut i: usize| {
        while bytes.get(i).is_some_and(u8::is_ascii_digit) {
            i += 1;
        }
        i
    };
    let sign = usize::from(matches!(bytes.first(), Some(b'-' | b'+')));
    if s[sign..].starts_with("Infinity") {
        return Some(if bytes[0] == b'-' { f64::NEG_INFINITY } else { f64::INFINITY });
    }
    let int_end = digits(sign);
    let mut end = int_end;
    if bytes.get(end) == Some(&b'.') {
        end = digits(end + 1);
    }
    if end == sign || (int_end == sign && end == sign + 1) {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let exponent = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'-' | b'+')));
        let exponent_end = digits(exponent);
        if exponent_end > exponent {
            end = exponent_end;
        }
    }
    s[..end].parse().ok()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Asc,
    Desc,
}

/// Compares what precedes a size's number: the text before a `(`, or the characters that are neither digits nor dots.
fn bucket_cmp(a: &str, z: &str) -> Ordering {
    fn rest(s: &str) -> impl Iterator<Item = u8> + '_ {
        s.bytes().filter(|b| !b.is_ascii_digit() && *b != b'.')
    }
    match (a.find('('), z.find('(')) {
        (Some(i), Some(j)) => a[..i].cmp(&z[..j]),
        (Some(i), None) => a[..i].bytes().cmp(rest(z)),
        (None, Some(j)) => rest(a).cmp(z[..j].bytes()),
        (None, None) => rest(a).cmp(rest(z)),
    }
}

pub fn compare_breakpoints(a: &str, z: &str, direction: Direction) -> Ordering {
    if a == z {
        return Ordering::Equal;
    }
    let units = bucket_cmp(a, z);
    if units.is_ne() {
        return units;
    }
    let order = parse_float(a).zip(parse_float(z)).and_then(|(x, y)| (x - y).partial_cmp(&0.0));
    match order {
        Some(order) if direction == Direction::Desc => order.reverse(),
        Some(order) => order,
        None => {
            if a < z {
                Ordering::Less
            } else {
                Ordering::Greater
            }
        }
    }
}

pub fn dimension(input: &str) -> Option<(f64, Option<&str>)> {
    let end = match_mantissa(input.as_bytes())?;
    let (num, unit) = input.split_at(end);
    if !unit.is_empty() && unit != "%" && !unit.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let value: f64 = num.parse().ok()?;
    Some((value, (!unit.is_empty()).then_some(unit)))
}
