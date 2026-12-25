use orisu_simd::{ByteTable, Utf16Index, find_byte, find_non_ascii, find_subslice, is_ascii};
use std::hint::black_box;
use std::time::Instant;

const NESTING: ByteTable = ByteTable::new(b"\\'\"([{");

fn bench(name: &str, bytes: usize, iters: u32, mut f: impl FnMut() -> usize) {
    for _ in 0..10 {
        black_box(f());
    }
    let mut best = f64::MAX;
    let mut sum = 0usize;
    for _ in 0..5 {
        let start = Instant::now();
        for _ in 0..iters {
            sum = sum.wrapping_add(black_box(f()));
        }
        let ns = start.elapsed().as_nanos() as f64 / f64::from(iters);
        best = best.min(ns);
    }
    black_box(sum);
    println!("{name:<28}{best:>10.1} ns{:>10.1} GB/s", bytes as f64 / best);
}

/// Measures the byte, table, ASCII, substring and UTF-16 kernels against scalar loops on a 1 MiB ASCII buffer.
pub fn run() -> Result<(), String> {
    let mut seed = b"flex items-center justify-between gap-4 rounded-md border border-slate-200 bg-white px-4 py-2 text-sm font-medium text-slate-900 hover:bg-slate-100 dark:bg-slate-950 ".to_vec();
    let mut line = seed.clone();
    while line.len() < 4096 {
        line.extend_from_slice(&seed);
    }
    line.truncate(4096);
    seed = line;
    let mut hay = Vec::with_capacity(1 << 20);
    while hay.len() < 1 << 20 {
        hay.extend_from_slice(&seed);
    }
    let hay = black_box(hay);
    let mut late = hay.clone();
    let last = late.len() - 17;
    late[last] = 0xc3;
    let late = black_box(late);
    let text = black_box(String::from_utf8(hay.clone()).map_err(|error| error.to_string())?);
    println!("{:<28}{:>10}{:>10}", "kernel", "time", "rate");
    bench("find_byte newline NEON", hay.len(), 100, || find_byte(b'\n', &hay, 0).unwrap_or(hay.len()));
    bench("find_byte newline scalar", hay.len(), 100, || {
        let mut pos = 0;
        while pos < hay.len() && hay[pos] != b'\n' {
            pos += 1;
        }
        pos
    });
    bench("ByteTable::find NEON", hay.len(), 100, || NESTING.find(&hay, 0).unwrap_or(hay.len()));
    bench("ByteTable::find scalar", hay.len(), 100, || {
        let mut pos = 0;
        while pos < hay.len() && !NESTING.has(hay[pos]) {
            pos += 1;
        }
        pos
    });
    bench("ByteTable::find_any NEON", hay.len(), 100, || NESTING.find_any(0, &hay, 0).unwrap_or(hay.len()));
    bench("ByteTable::find_any scalar", hay.len(), 100, || {
        let mut pos = 0;
        while pos < hay.len() && hay[pos] != 0 && !NESTING.has(hay[pos]) {
            pos += 1;
        }
        pos
    });
    bench("is_ascii NEON", hay.len(), 100, || usize::from(is_ascii(&hay)));
    bench("is_ascii scalar", hay.len(), 100, || usize::from(hay.iter().all(u8::is_ascii)));
    bench("find_non_ascii NEON", late.len(), 100, || find_non_ascii(&late, 0).unwrap_or(late.len()));
    bench("find_non_ascii scalar", late.len(), 100, || {
        let mut pos = 0;
        while pos < late.len() && late[pos].is_ascii() {
            pos += 1;
        }
        pos
    });
    bench("find_subslice NEON", hay.len(), 100, || find_subslice(b"zebra-not-there", &hay).unwrap_or(hay.len()));
    bench("find_subslice scalar", hay.len(), 100, || {
        let needle = b"zebra-not-there";
        let mut pos = 0;
        while pos + needle.len() <= hay.len() {
            if &hay[pos..pos + needle.len()] == needle {
                return pos;
            }
            pos += 1;
        }
        hay.len()
    });
    bench("Utf16Index ascii", text.len(), 100, || Utf16Index::new(&text).utf16_offset(text.len()));
    bench("utf16 width scalar ascii", text.len(), 100, || text.encode_utf16().count());
    Ok(())
}
