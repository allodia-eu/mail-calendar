// Bundles the TypeScript editor sources and the stylesheet into the single `editor.html` every
// client loads, and the library a web page drives it through (`composer-host.js`, with its types).
//
// The output is ONE self-contained file because that is what the four hosts can load: Apple's
// `loadHTMLString` and Linux's `include_str!` + `load_html` both hand WebKit a document with no
// real origin, so a `<script src>` (or an ES-module script, which carries origin semantics a
// classic script does not) has nothing to resolve against. Bundling to an IIFE sidesteps all of
// it: the sources stay ESM/TypeScript, and the artifact is the same inline `(() => {…})()` the
// editor has always shipped.
//
// The artifact is **committed**, unlike every other generated file in this repo. Not committing it
// would make bun a hard build dependency of the Rust workspace itself (`mailcal-linux` compiles the
// HTML in with `include_str!`, so it must exist at `cargo build` time), of MSBuild and of Gradle.
// `--check` buys back the guarantee that would otherwise be lost: it rebuilds and diffs, so a
// source edit that was never rebuilt fails the gate loudly instead of shipping stale.

import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// `import.meta.dir`, not `new URL(".", import.meta.url).pathname`: the latter yields `/C:/…` on
// Windows, which no file API here can open.
const ROOT = `${import.meta.dir}/`;
const OUTPUT = `${ROOT}dist/editor.html`;
const HOST_SCRIPT = `${ROOT}dist/composer-host.js`;
const HOST_TYPES = `${ROOT}dist/composer-host.d.ts`;
const PLACEHOLDER = "<!--EDITOR_BUNDLE-->";
const STYLES = "<!--EDITOR_STYLES-->";
const PRESET = "<!--EDITOR_PRESET-->";

const BANNER = `<!--
  GENERATED FILE; do not edit.

  Source: clients/composer/src/ (TypeScript, ESM). Rebuild with:
      cd clients/composer && bun run build

  Committed deliberately: every client loads this one file (Apple copies it, Windows Content-includes
  it, Android reads it from assets, Linux include_str!s it), and generating it at build time would
  make bun a prerequisite of cargo, MSBuild and Gradle. "bun run check" re-derives it and fails if
  this copy is stale.
-->
`;

/// One entry and everything it imports, as an inline classic script's body. Two entries: the editor
/// (`main.ts`) at the end of the body, and the head's script (`preset_main.ts`), which draws the
/// scheme and the page a host preset before any of the markup between them is painted.
async function bundle(entry: string): Promise<string> {
  const built = await Bun.build({
    entrypoints: [`${ROOT}src/${entry}`],
    target: "browser",
    format: "iife",
    // Deliberately unminified: this file is committed and diffed by the gate, so a readable diff is
    // worth more than the bytes. It is a local asset; nothing downloads it.
    minify: false,
  });
  if (!built.success) {
    for (const log of built.logs) console.error(log);
    throw new Error("editor bundle failed to build");
  }
  const [artifact] = built.outputs;
  if (!artifact || built.outputs.length !== 1) {
    throw new Error(`expected exactly one bundle artifact, got ${built.outputs.length}`);
  }
  return (await artifact.text()).trimEnd();
}

/// The stylesheets, in this order, as one sheet. The popovers come last: nothing in the editor's
/// own sheet reaches inside one, so the order changes no rule.
const STYLESHEETS = ["editor.css", "toolbar.css", "popovers.css"];

/// The stylesheet, indented back to where it sat when it lived in the shell, so the artifact reads
/// as one document rather than as two files stapled together.
async function styles(): Promise<string> {
  const sheets = await Promise.all(
    STYLESHEETS.map(async (name) => (await Bun.file(`${ROOT}src/${name}`).text()).trimEnd()),
  );
  const css = sheets.join("\n\n");
  const indented = css.replace(/^(?=.)/gm, "    ");
  return `<style>\n${indented}\n  </style>`;
}

async function render(): Promise<string> {
  const shell = await Bun.file(`${ROOT}src/index.html`).text();
  for (const marker of [PLACEHOLDER, STYLES, PRESET]) {
    if (!shell.includes(marker)) {
      throw new Error(`src/index.html is missing the ${marker} placeholder`);
    }
  }
  const stylesheet = await styles();
  const script = `<script>\n${await bundle("main.ts")}\n  </script>`;
  const preset = `<script>\n${await bundle("preset_main.ts")}\n  </script>`;
  // A function replacer, not the string itself: `String.replace` reads `$&`, `` $` ``, `$'` and
  // `$1` in a *replacement string* as patterns, so a source file containing one would splice the
  // shell's own text into the bundle. `--check` would then agree with the corrupted artifact,
  // because it re-derives it the same way.
  return (
    BANNER +
    shell
      .replace(STYLES, () => stylesheet)
      .replace(PRESET, () => preset)
      .replace(PLACEHOLDER, () => script)
  );
}

/// The library a web page that frames the editor drives it through (`src/composer_host.ts`), as one
/// ES module.
async function hostScript(): Promise<string> {
  const built = await Bun.build({
    entrypoints: [`${ROOT}src/composer_host.ts`],
    target: "browser",
    format: "esm",
    minify: false,
  });
  const [artifact] = built.outputs;
  if (!built.success || !artifact || built.outputs.length !== 1) {
    for (const log of built.logs) console.error(log);
    throw new Error("composer-host.js failed to build");
  }
  return `${HOST_BANNER}\n${(await artifact.text()).trimEnd()}\n`;
}

/// The library's types: the declarations of it and of the two modules it takes types from, as one
/// file, since a page loads it as one.
async function hostTypes(): Promise<string> {
  const out = mkdtempSync(join(tmpdir(), "composer-host-"));
  try {
    const tsc = Bun.spawnSync(
      [
        process.execPath,
        "--bun",
        "tsc",
        "--ignoreConfig",
        "--declaration",
        "--emitDeclarationOnly",
        "--strict",
        "--skipLibCheck",
        "--types",
        "",
        "--target",
        "esnext",
        "--module",
        "esnext",
        "--moduleResolution",
        "bundler",
        "--lib",
        "esnext,dom",
        "--newLine",
        "lf",
        "--outDir",
        out,
        `${ROOT}src/composer_host.ts`,
      ],
      { cwd: ROOT, stdout: "pipe", stderr: "pipe" },
    );
    if (tsc.exitCode !== 0) {
      console.error(tsc.stdout.toString(), tsc.stderr.toString());
      throw new Error("composer-host.d.ts failed to build");
    }
    const parts = await Promise.all(
      ["types", "wire", "composer_host"].map((name) => Bun.file(join(out, `${name}.d.ts`)).text()),
    );
    // The three are one file now: what they import from and re-export of each other goes.
    const local = /^(?:import|export)(?: type)? [^;]*from "\.\/\w+";\n/gm;
    const body = parts.map((part) => part.replace(local, "").trim()).join("\n\n");
    return `${HOST_BANNER}\n${body}\n`;
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

const HOST_BANNER = `// GENERATED FILE; do not edit. Built from clients/composer/src/composer_host.ts by
// "cd clients/composer && bun run build", and checked by "bun run check" like editor.html.`;

const outputs: [string, string][] = [
  [OUTPUT, await render()],
  [HOST_SCRIPT, await hostScript()],
  [HOST_TYPES, await hostTypes()],
];

if (Bun.argv.includes("--check")) {
  let stale = false;
  for (const [path, rendered] of outputs) {
    const name = path.slice(ROOT.length);
    const existing = await Bun.file(path)
      .text()
      .catch(() => "");
    if (existing !== rendered) {
      console.error(`clients/composer/${name} is stale: it does not match src/.`);
      stale = true;
    } else {
      console.log(`OK: clients/composer/${name} matches src/.`);
    }
  }
  if (stale) {
    console.error("Rebuild with:  cd clients/composer && bun run build");
    process.exit(1);
  }
} else {
  for (const [path, rendered] of outputs) {
    await Bun.write(path, rendered);
    console.log(`wrote ${path.slice(ROOT.length)} (${rendered.length} bytes)`);
  }
}
