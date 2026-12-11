# Changelog

All notable changes to this project are documented in this file.

This project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Write changes under `## [Unreleased]`, grouped by `### Breaking`, `### Added`, `### Changed`, `### Fixed` and similar headings.
The release workflow derives the version from them: `Breaking` or `Removed` bumps major (minor before 1.0),
`Added`, `Changed` or `Deprecated` bumps minor, anything else bumps patch.

## [Unreleased]

### Changed

- Long stylesheets and source files are faster to parse, scan and navigate in the editor.

## [0.6.0] - 2026-12-02

### Changed

- Compiling, rendering and scanning is faster. Checkout [benchmarks](BENCHMARKS.md) for numbers.
- Output and canonicalization follow Tailwind 4.3.5.

### Removed

- macOS x64 builds: the `@orisu/binding-darwin-x64` package is no longer published.
- Removed `mangle` option of the Vite plugin.

### Fixed

- `color-mix(…)` without a color interpolation method gets no fallback, and one with leading whitespace or a comment in its arguments uses the right fallback color and the `srgb` color space.
- `theme(boxShadow.sm)` and other legacy paths into a namespace with a `DEFAULT` value resolve to the CSS theme instead of the v3 default.
- `<!--` and `-->` between top-level rules are ignored instead of failing to parse or swallowing the next rule.

## [0.5.0] - 2026-11-08

### Changed

- The mangler also reads `ngClass`, `[ngClass]`, `class:list`, `:class`, `v-bind:class` and `[class]`; the language server also lints `*ClassName` attributes.
- `check` and the language server lint `classNames(…)` calls by default.
- The language server is faster: hover ~8×, colors ~2.5×, completion and diagnostics ~1.5×.
- `@import` resolution follows the package's `exports` condition order and searches `NODE_PATH`.
- CLI `--help` lists options in one format, with defaults.
- The language server detects Tailwind stylesheets by their imports, not by package name, and picks a better project for files outside every project.

### Fixed

- Vite `mangle` failing when other stylesheets use `@reference "tailwindcss"`.
- Crash on a tag ending in an unterminated quoted attribute; unquoted attributify values like `bg=red-500` in the language server.
- Invalid language server settings resetting all other settings; a wrongly typed `configFile` being ignored.
- `compile` accepting `polyfills` beyond 8 bits.
- Vite plugin accepting a malformed or unreadable saved mangle plan.
- `mangle` treating an unreadable scanned file as empty.
- `mangleModule` ignoring `variantGroups`.
- `ManglePlan.checkModule` accepting an unknown fragment kind.
- Scan returning no candidates after listing files or globs first.
- Crash on an invalid `@source not` pattern.
- Bogus glob for package manifests in auto source detection.
- The language server reporting version `0.1.0`, and searching ignored directories other than `node_modules` for stylesheets.

## [0.4.0] - 2026-11-04

### Added

- The Vite plugin's `mangle` option renames classes to short names in builds: in the stylesheet, in the class positions of the project's scripts (`class`/`className` and `*ClassName` attributes, `cn`, `clsx`, `cx`, `classnames`, `twMerge`, `twJoin`, `cva`, `classList`, `setAttribute("class", …)`) and in the `orisu/cn` merge table, so `cn` keeps merging them. A class used anywhere else (another stylesheet, HTML, Markdown, a string outside a class position, dynamic parts like `` `text-${size}` ``) keeps its name, and so do the classes in `mangle.keep` and in `@source inline(…)`. On the shadcn/ui docs the minified stylesheet drops from 435.2 KB / 63.4 KB gzip to 372.7 KB / 57.8 KB. An SSR build in another process reads the plan the client build saves in the Vite cache directory. `mangle` is off with attributify and supports one utility stylesheet per build.
- `MANGLE_UNTRACKED_CLASS`, `MANGLE_NAME_MERGER` and `MANGLE_CLASS_COLLISION` fail a `mangle` build when a bundled module uses a renamed class where it cannot be renamed, imports `tailwind-merge` or `tailwind-variants`, or a stylesheet outside the build uses a renamed class or a short name.
- Compile errors carry a diagnostic code: `error.code` in JavaScript and the diagnostic code in the language server. `INVALID_STYLESHEET` covers the errors Tailwind reports, and `CIRCULAR_IMPORT` a stylesheet that imports itself, naming the chain of imports.
- `Scanner.scanNew()` returns only the candidates found since the previous scan.
- `Features` and `Polyfills` are generated from the compiler, so they can no longer drift from it.

### Changed

- Output and canonicalization follow Tailwind 4.3.4.
- The Vite plugin builds only the candidates found since the previous build of a stylesheet, keeps the scanned files in a set for HMR lookups, and lints only the files changed since the last diagnostics run.
- `compileAsync` loads all the missing `@import`s of an attempt together instead of restarting once per import.
- Adding a file to the scanner walks only the directories that lead to it instead of the whole source tree.
- The language server recompiles only the projects whose stylesheets changed, recompiles a project whose memory has grown far beyond its initial size, and finds misspelling suggestions among classes of similar length only.

### Fixed

- The scanner no longer turns invalid UTF-8 into strings without checking it.
- The scanner cache is invalidated when the scanner's code changes, not only on a new version, and concurrent writers no longer share a temporary file.
- Canonicalizing from Node and the language server no longer aliases the compiler it reads.
- A stylesheet that imports itself fails with `CIRCULAR_IMPORT` instead of hitting the depth limit, and the depth limit message no longer has a stray `)`.

## [0.3.0] - 2026-10-31

### Changed

- Scanning is faster and uses less memory. Each file is read, extracted and dropped in one pass, repeated lines are extracted once, and paths are matched by bytes: on the shadcn/ui docs a scan takes 73.7 ms instead of 106.1 ms and peaks at 106.2 MB instead of 122.8 MB. The scanner cache also keeps the directory walk, so a warm scan only checks the stats of walked directories and ignore files and takes 16.7 ms instead of 25.0 ms. It is now one file per set of sources (`scanner-<hash>.bin`), so CSS roots sharing a cache directory, as in Vite, no longer evict each other; caches from older versions are not read. `Scanner.files` no longer reads the files, and `orisu check` no longer extracts candidates to find them.

### Fixed

- `translate-*`, `translate-x-*`, `translate-y-*` and `translate-z-*` with a theme, fraction or arbitrary value (e.g. `-translate-x-1/2`) emit the `@property --tw-translate-*` rules again. Without them the unset axis was invalid and `translate` was dropped.

## [0.2.0] - 2026-10-30

### Changed

- `orisu/cn` ships a much smaller merge table: names are stored sorted and front-coded, and the erase lists are deduplicated. On the shadcn/ui docs the `cn` bundle drops from 114.1 KB minified / 17.5 KB gzip to 36.5 KB / 14.0 KB with identical output, and the table costs 596 KB of heap instead of 949 KB. A table module generated by an older version has to be generated again.

## [0.1.0] - 2026-10-20

### Added

- Initial release.
