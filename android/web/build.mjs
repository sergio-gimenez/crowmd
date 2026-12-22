// Builds everything the WebView loads into dist/web, which Gradle packs as
// assets. What the desktop app already has (preview, MathJax, Mermaid, the
// color schemes) is taken from there, so there is one copy.
import { build } from "esbuild";
import { cp, mkdir, readFile, readdir, rm, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { parsePalettes } from "./palettes.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "../..");
const out = join(here, "dist/web");

await rm(join(here, "dist"), { recursive: true, force: true });
await mkdir(join(out, "fonts"), { recursive: true });

const { metafile } = await build({
  absWorkingDir: here,
  entryPoints: { editor: "src/main.js" },
  bundle: true,
  // One chunk per code language, loaded when a note first uses it.
  splitting: true,
  format: "esm",
  outdir: out,
  chunkNames: "chunks/[name]-[hash]",
  minify: true,
  target: "chrome111",
  legalComments: "none", // licenses.txt has them whole
  metafile: true,
  logLevel: "warning",
});

await cp(join(here, "static"), out, { recursive: true });
await cp(join(repo, "assets/web"), out, { recursive: true });
await rm(join(out, "render.js")); // the desktop's off-screen renderer

const palettes = parsePalettes(await readFile(join(repo, "src/palette.rs"), "utf8"));
await writeFile(join(out, "palettes.json"), JSON.stringify(palettes));

// The families under the names preview.css asks for, without "Variable".
let css = "";
for (const [pkg, sheets] of [
  ["inter", ["wght.css", "wght-italic.css"]],
  ["newsreader", ["opsz.css", "opsz-italic.css"]],
  ["jetbrains-mono", ["wght.css"]],
]) {
  const dir = join(here, "node_modules/@fontsource-variable", pkg);
  for (const sheet of sheets) {
    css += (await readFile(join(dir, sheet), "utf8"))
      .replaceAll(/font-family: '(.+?) Variable'/g, "font-family: '$1'")
      .replaceAll("./files/", "fonts/");
  }
  await cp(join(dir, "LICENSE"), join(out, "fonts", `${pkg}-LICENSE`));
}
await writeFile(join(out, "fonts.css"), css);
for (const [, file] of css.matchAll(/url\(fonts\/([^)]+)\)/g)) {
  const pkg = ["jetbrains-mono", "newsreader", "inter"].find((p) => file.startsWith(p));
  await cp(join(here, "node_modules/@fontsource-variable", pkg, "files", file), join(out, "fonts", file));
}

// The licenses ask for their text to travel with the code.
const packages = new Set(
  Object.keys(metafile.inputs).flatMap((path) => path.match(/^node_modules\/((?:@[^/]+\/)?[^/]+)\//)?.[1] ?? []),
);
const text = async (name, path) => `${name}\n\n${(await readFile(path, "utf8")).trim()}`;
const notices = [
  await text("MathJax", join(repo, "assets/web/mathjax/LICENSE")),
  await text("Mermaid", join(repo, "assets/web/mermaid/LICENSE")),
  await text("Lucide icons", join(here, "licenses/lucide.txt")),
];
for (const name of [...packages].sort()) {
  const dir = join(here, "node_modules", name);
  const file = (await readdir(dir)).find((f) => /^licen[sc]e/i.test(f));
  if (!file) throw new Error(`${name} has no license file`);
  notices.push(await text(name, join(dir, file)));
}
await writeFile(join(out, "licenses.txt"), notices.join(`\n\n${"-".repeat(72)}\n\n`) + "\n");

console.log(`web: ${(await readdir(join(out, "chunks"))).length} chunks, ${palettes.length} color schemes`);
