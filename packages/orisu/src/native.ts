import { existsSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import type { DiagnosticCode } from "./codes.ts";

export type { DiagnosticCode } from "./codes.ts";
export { Features, Polyfills } from "./flags.ts";

export interface ChangedContent {
  file?: string;
  content?: string;
  extension: string;
}

export interface GlobEntry {
  base: string;
  pattern: string;
}

export interface SourceEntry {
  base: string;
  pattern: string;
  negated: boolean;
}

export interface CandidateWithPosition {
  candidate: string;
  position: number;
}

export interface Scanner {
  scan(): string[];
  /** Candidates found since the previous scan, sorted. */
  scanNew(): string[];
  scanFiles(input: ChangedContent[]): string[];
  getCandidatesWithPositions(input: ChangedContent): CandidateWithPosition[];
  readonly files: string[];
  readonly scannedFiles: string[];
  readonly globs: GlobEntry[];
  readonly normalizedSources: GlobEntry[];
}

export interface LoadedStylesheet {
  path: string;
  base: string;
  content: string;
}

export interface ClassEntry {
  name: string;
  modifiers: string[];
}

export interface VariantEntry {
  name: string;
  isArbitrary: boolean;
  values: string[];
  hasDash: boolean;
}

export interface ThemeEntry {
  key: string;
  value: string;
  options: number;
}

export interface MergeTable {
  prefix: string | null;
  keys: string[];
  values: number[];
  erases: number[][];
}

export interface DiagnosticEdit {
  start: number;
  end: number;
  text: string;
}

export interface DiagnosticPosition {
  offset: number;
  line: number;
  column: number;
}

export interface Diagnostic {
  code: DiagnosticCode;
  severity: "error" | "warn";
  message: string;
  file: string;
  start: DiagnosticPosition;
  end: DiagnosticPosition;
  labels: { start: number; end: number; message: string }[];
  fixes: { title: string; edits: DiagnosticEdit[] }[];
  data: Record<string, string>;
  rendered: string;
}

export type CompilerRoot = null | "none" | GlobEntry;

export interface CanonicalizeOptions {
  rem?: number;
  collapse?: boolean;
  logicalToPhysical?: boolean;
}

export interface AttributifyOptions {
  prefix: string;
  prefixedOnly: boolean;
}

export interface Compiler {
  build(candidates: string[]): string;
  readonly features: number;
  readonly sources: SourceEntry[];
  readonly root: CompilerRoot;
  readonly prefix: string | null;
  readonly important: boolean;
  readonly attributify: AttributifyOptions | null;
  readonly invalidCandidates: string[];
  candidatesToCss(classes: string[]): (string | null)[];
  getClassOrder(classes: string[]): (number | null)[];
  getClassList(): ClassEntry[];
  getVariants(): VariantEntry[];
  getVariantSelectors(root: string, value?: string | null, modifier?: string | null): string[];
  printCandidates(classes: string[]): string[][];
  canonicalizeCandidates(candidates: string[], options?: CanonicalizeOptions | null): string[];
  themeEntries(): ThemeEntry[];
  resolveThemeValue(path: string, forceInline?: boolean | null): string | null;
  utilityNames(): string[];
  variantNames(): string[];
  merge(classes: string[]): string;
  mergeTable(classes: string[]): MergeTable;
}

export interface NativeCompileOptions {
  base?: string;
  polyfills?: number;
}

interface NativeCompiler extends Omit<Compiler, "build"> {
  buildChanged(candidates: string[]): string | null;
}

interface RawScanner extends Scanner {
  scanFileBytes(source: Uint8Array, extension: string): string[];
}

interface Binding {
  Scanner: new (options: { sources?: SourceEntry[]; attributify?: AttributifyOptions | null; cache?: string }) => RawScanner;
  compile(
    css: string,
    options?: NativeCompileOptions,
    loadStylesheet?: (id: string, base: string) => LoadedStylesheet,
  ): NativeCompiler;
  compileBytes(
    source: Uint8Array,
    options?: NativeCompileOptions,
    loadStylesheet?: (id: string, base: string) => LoadedStylesheet,
  ): NativeCompiler;
  expandVariantGroups(code: string): string | null;
  check(entry: string, files: string[], fix?: boolean): Diagnostic[];
  resolveCss(id: string, base: string): string | null;
  lsp(): void;
}

const BINDINGS: Record<string, string[]> = {
  "darwin-arm64": ["darwin-arm64"],
  "linux-x64": ["linux-x64-gnu", "linux-x64-musl"],
  "linux-arm64": ["linux-arm64-gnu", "linux-arm64-musl"],
  "win32-x64": ["win32-x64-msvc"],
  "win32-arm64": ["win32-arm64-msvc"],
};

const load = (): Binding => {
  const require = createRequire(import.meta.url);
  const override = process.env.ORISU_NATIVE_PATH;
  if (override) return require(override) as Binding;
  const target = `${process.platform}-${process.arch}`;
  const local = fileURLToPath(new URL(`../orisu.${target}.node`, import.meta.url));
  if (existsSync(local)) return require(local) as Binding;
  const errors: unknown[] = [];
  for (const name of BINDINGS[target] ?? []) {
    try {
      return require(`@orisu/binding-${name}`) as Binding;
    } catch (error) {
      errors.push(error);
    }
  }
  throw new Error(`orisu: no native binding for ${target}; install \`@orisu/binding-${BINDINGS[target]?.[0] ?? target}\``, {
    cause: errors[0],
  });
};

const binding = load();

/** Keeps the last CSS on the JS side, so an unchanged build costs no copy of the stylesheet. */
const cachingBuild = (compiler: NativeCompiler): Compiler => {
  let css = "";
  return Object.assign(compiler, { build: (candidates: string[]): string => (css = compiler.buildChanged(candidates) ?? css) });
};

const encoder = new TextEncoder();

export const Scanner = Object.assign(
  function (options: { sources?: SourceEntry[]; attributify?: AttributifyOptions | null; cache?: string }) {
    const scanner = new binding.Scanner(options);
    if (typeof scanner.scanFileBytes !== "function") return scanner;
    const scanFiles = scanner.scanFiles.bind(scanner);
    return Object.assign(scanner, {
      scanFiles: (input: ChangedContent[]): string[] => {
        const out = new Set<string>();
        for (const item of input) {
          if (item.file !== undefined || item.content === undefined || item.content.length <= 65536) {
            for (const candidate of scanFiles([item])) out.add(candidate);
          } else {
            for (const candidate of scanner.scanFileBytes(encoder.encode(item.content), item.extension)) out.add(candidate);
          }
        }
        return [...out];
      },
    });
  },
  { prototype: binding.Scanner.prototype },
) as unknown as Binding["Scanner"];

const compileBinding = (
  css: string,
  options?: NativeCompileOptions,
  loadStylesheet?: (id: string, base: string) => LoadedStylesheet,
): NativeCompiler =>
  typeof binding.compileBytes === "function" ? binding.compileBytes(encoder.encode(css), options, loadStylesheet) : binding.compile(css, options, loadStylesheet);
/** Lints `files` against the design system of `entry`; with `fix`, writes the fixes back. */
export const check = binding.check;
export const resolveCss = binding.resolveCss;
/** Serves the language server over stdio until the client exits. */
export const lsp = binding.lsp;
/** Expands `hover:(a b)` variant groups inside the string literals of `code`; `null` when none were found. */
export const expandVariantGroups = binding.expandVariantGroups;
/** Compiles synchronously; `@import` needs {@link compileAsync}. */
export const compile = (css: string, options?: NativeCompileOptions): Compiler => cachingBuild(compileBinding(css, options));

/**
 * Compiles with asynchronously loaded `@import`s: the binding asks for them synchronously,
 * so unknown ones compile as empty, get loaded together, and compilation restarts.
 */
export const compileAsync = async (
  css: string,
  options: NativeCompileOptions,
  load: (id: string, base: string) => Promise<LoadedStylesheet>,
): Promise<Compiler> => {
  const sheets = new Map<string, LoadedStylesheet>();
  for (;;) {
    const missing: [string, string][] = [];
    const loadSheet = (id: string, base: string): LoadedStylesheet => {
      const sheet = sheets.get(id + "\0" + base);
      if (sheet) return sheet;
      missing.push([id, base]);
      return { path: id, base, content: "" };
    };
    let compiler: NativeCompiler | undefined;
    let failure: unknown;
    try {
      compiler = compileBinding(css, options, loadSheet);
    } catch (error) {
      failure = error;
    }
    if (missing.length === 0) {
      if (compiler) return cachingBuild(compiler);
      throw failure;
    }
    await Promise.all(missing.map(async ([id, base]) => sheets.set(id + "\0" + base, await load(id, base))));
  }
};
