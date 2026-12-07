import { readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { gzipSync } from "node:zlib";

const [work, command, scenario, k, mode] = process.argv.slice(2);
const { entry, root, modules, orisu } = JSON.parse(readFileSync(join(work, "config.json"), "utf8"));
const { encodeMergeTable } = await import(join(orisu, "table.js"));
const require = createRequire(join(modules, "noop.js"));
const base = dirname(entry);
const css = readFileSync(entry, "utf8");
const twDir = dirname(require.resolve("tailwindcss/package.json"));
const twPath = (id) => (id === "tailwindcss" ? join(twDir, "index.css") : join(twDir, id.slice(12).replace(/(\.css)?$/, ".css")));
const customCssResolver = async (id) => (id === "tailwindcss" || id.startsWith("tailwindcss/") ? twPath(id) : undefined);
const absoluteCss = css.replace(/@import\s+(["'])(tailwindcss(?:\/[^"']*)?)\1/g, (_, quote, id) => `@import ${quote}${twPath(id)}${quote}`);
const data = () => JSON.parse(readFileSync(join(work, "data.json"), "utf8"));

const sourcesOf = (compiler) => {
  const top = compiler.root;
  const sources = top === "none" ? [] : top === null ? [{ base: root, pattern: "**/*", negated: false }] : [{ ...top, negated: false }];
  return sources.concat(compiler.sources);
};

/**
 * UnoCSS resolves `theme(…)` in an arbitrary value from a fixed theme table, so the project's `theme(spacing.4)` gets Tailwind's
 * dynamic spacing.
 */
const spacingOf = (candidates) => {
  const spacing = {};
  for (const [, n] of candidates.join(" ").matchAll(/theme\(spacing\.(\d+(?:\.\d+)?)\)/g)) spacing[n] = `calc(var(--spacing) * ${n})`;
  return spacing;
};

/** The project's `@theme` declarations as an UnoCSS theme, so both engines match the same classes. */
const unoTheme = (spacing) => {
  const namespaces = [["color-", "colors"], ["radius-", "radius"], ["breakpoint-", "breakpoint"]];
  const theme = { colors: {}, radius: {}, breakpoint: {}, spacing };
  for (const block of css.matchAll(/@theme[^{]*\{([^}]*)\}/g)) {
    for (const [, name, value] of block[1].matchAll(/--([\w-]+)\s*:\s*([^;]+);/g)) {
      const namespace = namespaces.find(([prefix]) => name.startsWith(prefix));
      if (namespace) theme[namespace[1]][name.slice(namespace[0].length)] = value.trim();
    }
  }
  return theme;
};

const engines = {
  tailwind: async () => {
    const { compile, __unstable__loadDesignSystem } = require("@tailwindcss/node");
    const { Scanner } = require("@tailwindcss/oxide");
    const createScanner = (compiler, extra = {}) => new Scanner({ sources: sourcesOf(compiler), ...extra });
    return {
      compile: () => compile(css, { base, onDependency: () => {}, customCssResolver }),
      scanner: createScanner,
      scan: async (compiler) => {
        const scanner = createScanner(compiler);
        return { candidates: scanner.scan(), files: scanner.files };
      },
      build: (compiler, candidates) => ({ css: compiler.build(candidates) }),
      loadDs: () => __unstable__loadDesignSystem(absoluteCss, { base }),
    };
  },
  orisu: async () => {
    const { compile, Scanner } = await import(join(orisu, "index.js"));
    const createScanner = (compiler, extra = {}) =>
      new Scanner({ sources: sourcesOf(compiler), attributify: compiler.attributify, ...extra });
    return {
      compile: () => compile(css, { base }),
      scanner: createScanner,
      scan: async (compiler) => {
        const scanner = createScanner(compiler);
        return { candidates: scanner.scan(), files: scanner.files };
      },
      build: (compiler, candidates) => ({ css: compiler.build(candidates) }),
      loadDs: () => compile(css, { base }),
    };
  },
  unocss: async (candidates) => {
    const { createGenerator } = await import(require.resolve("@unocss/core"));
    const presetWind4 = (await import(require.resolve("@unocss/preset-wind4"))).default;
    const options = { presets: [presetWind4()], theme: unoTheme(spacingOf(candidates)) };
    return {
      compile: async () => {
        const uno = await createGenerator(options);
        await uno.generate([], { preflights: true });
        return uno;
      },
      scan: async (uno, files) => {
        const tokens = new Set();
        for (const file of files) await uno.applyExtractors(readFileSync(file, "utf8"), file, tokens);
        return { candidates: [...tokens] };
      },
      build: async (uno, candidates) => {
        const { css, matched } = await uno.generate(candidates, { preflights: true });
        return { css, matched: matched.size };
      },
    };
  },
};

const cnCalls = () => {
  const calls = [];
  const walk = (dir) => {
    for (const item of readdirSync(dir, { withFileTypes: true })) {
      if (item.name === "node_modules" || item.name.startsWith(".")) continue;
      const path = join(dir, item.name);
      if (item.isDirectory()) walk(path);
      else if (/\.tsx?$/.test(item.name)) {
        for (const call of readFileSync(path, "utf8").matchAll(/\bcn\(([^()]*(?:\([^()]*\)[^()]*)*)\)/g)) {
          const args = [...call[1].matchAll(/"([^"]*)"/g)].map((arg) => arg[1]).filter(Boolean);
          if (args.length > 0) calls.push(args.join(" "));
        }
      }
    }
  };
  walk(root);
  return calls;
};

const prepare = async () => {
  const out = {};
  for (const name of ["tailwind", "orisu"]) {
    const engine = await engines[name]();
    const compiler = await engine.compile();
    const { candidates, files } = await engine.scan(compiler);
    out[name] = { css: (await engine.build(compiler, candidates)).css, candidates: candidates.sort(), files };
  }
  const { tailwind, orisu } = out;
  if (JSON.stringify(tailwind.candidates) !== JSON.stringify(orisu.candidates)) throw new Error("scanned candidates differ");
  if (tailwind.css !== orisu.css) {
    writeFileSync(join(work, "tailwind.css"), tailwind.css);
    writeFileSync(join(work, "orisu.css"), orisu.css);
    throw new Error(`CSS differs: ${join(work, "tailwind.css")} vs ${join(work, "orisu.css")}`);
  }
  const hmrFile = orisu.files.find((file) => file.endsWith(".tsx") && readFileSync(file, "utf8").includes("className=\""));
  if (!hmrFile) throw new Error("no .tsx file with className=\" to edit");
  const calls = cnCalls();
  const mergeTable = (await (await engines.orisu()).compile()).mergeTable(orisu.candidates);
  writeFileSync(join(work, "data.json"), JSON.stringify({ candidates: orisu.candidates, files: orisu.files, cn: calls, hmrFile, mergeTable }));
  process.stdout.write(
    `${orisu.files.length} files, ${orisu.candidates.length} candidates, ${orisu.css.length} bytes of identical CSS, ` +
      `${calls.length} cn calls (${new Set(calls).size} distinct)\n`,
  );

  const unocss = await engines.unocss(orisu.candidates);
  const unocssCompiler = await unocss.compile();
  const { candidates: tokens } = await unocss.scan(unocssCompiler, orisu.files);
  const built = await unocss.build(unocssCompiler, orisu.candidates);
  process.stdout.write(
    `unocss: ${tokens.length} tokens, ${built.matched} candidates matched, ${built.css.length} bytes of CSS\n`,
  );
};

const run = async (impl) => {
  const K = Number(k);
  const { candidates, files, cn: calls, hmrFile } = data();
  const hmrSource = readFileSync(hmrFile, "utf8");
  const engine = impl === "cn" ? null : await engines[impl](candidates);
  let seed = 7;
  const pick = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff), candidates[seed % candidates.length]);
  const cnOf = async () => {
    if (impl === "tailwind") {
      const { twMerge } = require("tailwind-merge");
      const { clsx } = require("clsx");
      return (...args) => twMerge(clsx(args));
    }
    if (impl === "cn") return require("cn").cn;
    const { cn, registerMergeTable } = await import(join(orisu, "cn.js"));
    registerMergeTable(encodeMergeTable((await engine.compile()).mergeTable(candidates)));
    return cn;
  };

  const scenarios = {
    compile: async () => async () => {
      for (let i = 0; i < K; i++) await engine.compile();
    },
    scan: async () => {
      const compiler = await engine.compile();
      await engine.scan(compiler, files);
      return async () => {
        for (let i = 0; i < K; i++) await engine.scan(compiler, files);
      };
    },
    "scan-cached": async () => {
      const compiler = await engine.compile();
      const cache = join(work, "deps", "scanner-cache");
      rmSync(cache, { recursive: true, force: true });
      engine.scanner(compiler, { cache }).scan();
      return async () => {
        for (let i = 0; i < K; i++) engine.scanner(compiler, { cache }).scan();
      };
    },
    build: async () => {
      const compilers = [];
      for (let i = 0; i < K; i++) compilers.push(await engine.compile());
      return async () => {
        for (const compiler of compilers) await engine.build(compiler, candidates);
      };
    },
    "cold-start": async () => async () => {
      for (let i = 0; i < K; i++) {
        const compiler = await engine.compile();
        const { candidates } = await engine.scan(compiler, files);
        await engine.build(compiler, candidates);
      }
    },
    hmr: async () => {
      const compiler = await engine.compile();
      const scanner = engine.scanner(compiler);
      engine.build(compiler, scanner.scan());
      const edits = Array.from({ length: K }, (_, i) => hmrSource.replace("className=\"", `className="w-[${i + 1}.25px] `));
      return () => {
        for (const content of edits) engine.build(compiler, scanner.scanFiles([{ content, extension: "tsx" }]));
      };
    },
    "hmr-no-new-class": async () => {
      const compiler = await engine.compile();
      const scanner = engine.scanner(compiler);
      engine.build(compiler, scanner.scan());
      return () => {
        for (let i = 0; i < K; i++) engine.build(compiler, scanner.scanFiles([{ content: `${hmrSource}\n// ${i}`, extension: "tsx" }]));
      };
    },
    "canonicalize-cold": async () => {
      const systems = [];
      for (let i = 0; i < K; i++) systems.push(await engine.loadDs());
      const list = Array.from({ length: 200 }, pick);
      return () => {
        for (const ds of systems) ds.canonicalizeCandidates(list, { rem: 16 });
      };
    },
    "canonicalize-warm": async () => {
      const ds = await engine.loadDs();
      ds.canonicalizeCandidates(["p-4"], { rem: 16 });
      const lists = Array.from({ length: K }, () => Array.from({ length: 50 }, pick));
      return () => {
        for (const list of lists) ds.canonicalizeCandidates(list, { rem: 16 });
      };
    },
    cn: async () => {
      const cn = await cnOf();
      cn("p-2 p-4");
      const batch = Array.from({ length: K }, (_, i) => calls[i % calls.length]);
      return () => {
        for (const call of batch) cn(call);
      };
    },
    "cn-once": async () => {
      const cn = await cnOf();
      cn("p-2 p-4");
      const distinct = [...new Set(calls)];
      return () => {
        for (const call of distinct) cn(call);
      };
    },
  };

  gc();
  const heap = process.memoryUsage().heapUsed;
  const measured = await scenarios[scenario]();
  const start = process.hrtime.bigint();
  if (mode === "1") await measured();
  const ms = Number(process.hrtime.bigint() - start) / 1e6;
  gc();
  const retained = process.memoryUsage().heapUsed - heap;
  if (mode === "1") process.stdout.write(`${ms} ${process.resourceUsage().maxRSS * 1024} ${retained}\n`);
};

const bundle = async () => {
  const { build } = require("esbuild");
  const { mergeTable } = JSON.parse(readFileSync(join(work, "data.json"), "utf8"));
  const mergeModule = join(orisu, "merge.js");
  const entries = {
    tailwind: `import { clsx } from "clsx"; import { twMerge } from "tailwind-merge"; export const cn = (...args) => twMerge(clsx(args));`,
    cn: `export { cn } from "cn";`,
    orisu: `export { cn } from ${JSON.stringify(join(orisu, "cn.js"))};`,
  };
  const mergeTablePlugin = {
    name: "merge-table",
    setup(build) {
      build.onResolve({ filter: /^#merge-table$/ }, () => ({ path: "merge-table", namespace: "merge-table" }));
      build.onLoad({ filter: /.*/, namespace: "merge-table" }, () => ({
        resolveDir: orisu,
        contents:
          `import { registerMergeTable } from ${JSON.stringify(mergeModule)}; ` +
          `registerMergeTable(${JSON.stringify(encodeMergeTable(mergeTable))});`,
      }));
    },
  };
  const sizes = [];
  for (const [name, contents] of Object.entries(entries)) {
    const result = await build({
      stdin: { contents, resolveDir: modules, loader: "js" },
      bundle: true,
      minify: true,
      format: "esm",
      write: false,
      plugins: [mergeTablePlugin],
    });
    const code = result.outputFiles[0].contents;
    sizes.push(`${name} ${code.length} ${gzipSync(code).length}`);
  }
  process.stdout.write(`${sizes.join("\n")}\n`);
};

await (command === "prepare" ? prepare() : command === "bundle" ? bundle() : run(command));
