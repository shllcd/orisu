# Benchmarks

orisu vs Tailwind 4.3.5 and UnoCSS 66.14.0 with its Tailwind 4 preset on the [shadcn/ui](https://github.com/shadcn-ui/ui)
docs at a pinned commit: 4893 files, 18861 candidates, 512 KB of CSS. Before measuring, the bench checks that Tailwind and orisu
find the same candidates and produce byte-identical CSS; UnoCSS has its own extractors and output format, so it only shares the
project. Apple M3, Node 26.

```sh
cargo xtask bench-tailwind [scenario...]
```

Time is per iteration, the minimum over 5 runs. Memory is the process's peak RSS, Node included.

## Compiler

| Scenario           | Time, Tailwind |    orisu |    UnoCSS | ×Tailwind | ×UnoCSS | Memory, Tailwind |     orisu |   UnoCSS | ×Tailwind | ×UnoCSS |
| ------------------ | -------------: | -------: | --------: | --------: | ------: | ---------------: | --------: | -------: | --------: | ------: |
| compile            |         8.9 ms |   1.3 ms |   453.1 µs |      6.7× |    0.3× |         110.3 MB |   75.2 MB |  86.6 MB |      1.5× |    1.2× |
| scan               |       143.1 ms |  67.9 ms |   873.5 ms |      2.1× |   12.9× |         159.4 MB |  114.7 MB | 231.6 MB |      1.4× |    2.0× |
| scan, cached       |                |  16.1 ms |           |           |         |                  |  163.2 MB |          |           |         |
| build              |        66.0 ms |   7.1 ms |    57.1 ms |      9.3× |    8.0× |         245.8 MB |  135.8 MB | 187.8 MB |      1.8× |    1.4× |
| cold start         |       228.4 ms |  77.7 ms |  1054.6 ms |      2.9× |   13.6× |         236.1 MB |  133.9 MB | 258.0 MB |      1.8× |    1.9× |
| HMR                |        17.4 ms | 514.6 µs |           |     33.8× |         |         314.1 MB |  105.7 MB |          |      3.0× |         |
| HMR, no new class  |       149.4 µs |  11.1 µs |           |     13.5× |         |         172.3 MB |   94.4 MB |          |      1.8× |         |
| canonicalize, cold |      1081.2 ms |  24.9 ms |           |     43.5× |         |         987.3 MB |  134.7 MB |          |      7.3× |         |
| canonicalize, warm |         3.6 ms |  65.7 µs |           |     54.1× |         |         471.0 MB |  104.6 MB |          |      4.5× |         |

Tailwind has no scan cache, so `scan, cached` has no counterpart. UnoCSS has no scan cache, per-change rebuild or
canonicalization, so it has no row for `scan, cached`, `HMR` and `canonicalize`.

The engines do not do the same work in every row. `compile` parses the project's stylesheet for Tailwind and orisu and only
resolves the theme it is handed for UnoCSS. `scan` is each engine's own extraction: UnoCSS' extractors find 134531 tokens where
orisu's scan finds 18861 candidates. `build` renders the same 18861 candidates in all three and is the row to compare. The CSS
is not: UnoCSS' preset renders rules for 3401 of them, 305 KB, while orisu's 512 KB also hold the project's theme, its
`@custom-variant` rules and the imported `tw-animate-css`, none of which UnoCSS reads. The bench hands UnoCSS the project's
theme, the `@theme` declarations of `globals.css` and the `theme(spacing.…)` references of arbitrary values translated into a
JavaScript theme, so the same classes resolve.

## Language server

`orisu-lsp` against `@tailwindcss/language-server` 0.16.0 with the project's Tailwind 4.3.5, both driven over stdio by the
same client on the same project. Requests target `registry/new-york-v4/ui/sidebar.tsx`.

```sh
cargo xtask bench-lsp [scenario...]
```

| Scenario           | Time, Tailwind |   orisu |       | Memory, Tailwind |   orisu |      |
| ------------------ | -------------: | ------: | ----: | ---------------: | ------: | ---: |
| startup            |      2578.7 ms | 51.2 ms | 50.4× |         621.2 MB | 87.6 MB | 7.1× |
| completion         |        29.3 ms |  508 µs | 57.7× |         659.5 MB | 86.9 MB | 7.6× |
| completion resolve |       118.3 µs | 43.9 µs |  2.7× |         509.6 MB | 85.0 MB | 6.0× |
| hover              |         2.8 ms | 29.6 µs | 94.7× |         547.0 MB | 85.7 MB | 6.4× |
| diagnostics        |        12.8 ms |  477 µs | 26.8× |         530.5 MB | 87.8 MB | 6.0× |
| colors             |         3.6 ms |  299 µs | 12.0× |         618.4 MB | 86.8 MB | 7.1× |

Memory is the server process's own; time is the client's wait, response parsing included. `startup`
runs from spawning the server to the first non-empty completion list and counts the whole session; the other rows are
per request after warm-up, measured like the compiler rows. `diagnostics` sends a full-text change that adds a new class
and waits for the published diagnostics. Tailwind debounces diagnostics by 500 ms; the bench turns that off with its
`testMode` option so the row compares work, not the delay.

The servers don't answer identically. A completion at the start of a class lists 26614 items from Tailwind and the first
1000 from orisu, marked incomplete so the editor asks again as you type. orisu finds 52 colors in the document, Tailwind
none: the shadcn theme defines its colors through `var(…)`, which orisu resolves. After the edit, both report the same two
class conflicts; orisu suggests three canonical classes, Tailwind two.

## cn

The 1524 `cn(…)` calls (727 distinct) found in the project, against `clsx` 2.1.1 + `tailwind-merge` 3.7.0 (the classic
shadcn/ui `cn`) and [`cn`](https://github.com/shadcn-ui/cn) 0.2.6.

|                              | clsx + tailwind-merge |      cn | orisu/cn |
| ---------------------------- | --------------------: | ------: | -------: |
| Time per call                |               1.48 µs | 0.51 µs |  0.26 µs |
| Time, each call once         |                5.2 ms |  7.4 ms |   3.2 ms |
| Retained JS heap             |                1.3 MB |  615 KB |   594 KB |
| Bundle, minified             |               27.1 KB | 25.4 KB |  36.5 KB |
| Bundle, gzip                 |                8.5 KB | 10.4 KB |  14.1 KB |

"Per call" repeats the calls 20000 times, so caches are warm. "Each call once" is the first render: no cache hits.
Retained heap is measured after the warm run and includes caches and the merge table.
