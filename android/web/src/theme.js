// Port of `preview_json` in the desktop's src/theme.rs: a color scheme
// becomes the CSS variables of the page and the colors of the diagrams.

export const ROLES = [
  "comment", "keyword", "string", "number", "constant", "function", "type", "operator",
  "punct", "tag", "attribute", "property", "escape", "regex", "inserted", "deleted",
];

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

export const rgba = (hex, a) => `rgba(${rgb(hex).join(",")},${a})`;

export function mix(a, b, t) {
  const [x, y] = [rgb(a), rgb(b)];
  return "#" + x.map((v, i) => Math.round(v * (1 - t) + y[i] * t).toString(16).padStart(2, "0")).join("");
}

/** `accent` is the system's, for the scheme that has none of its own. */
export function makeTheme(palette, { dark, accent: system, serif }) {
  const c = dark ? palette.dark : palette.light;
  const accent = c.accent || system;
  const role = (r) => (r === "inserted" ? c.green : r === "deleted" ? c.red : c[r]);
  const vars = {
    "--bg": c.bg,
    "--surface": c.surface,
    "--fg": c.fg,
    "--heading": c.heading,
    "--accent": accent,
    "--code-inline": c.code_inline,
    "--quote": c.quote,
    "--green": c.green,
    "--red": c.red,
    "--yellow": c.yellow,
    "--blue": c.blue,
    "--purple": c.purple,
    "--sheet": rgba(c.surface, 0.5),
    "--code-font": '"JetBrains Mono"',
  };
  for (const r of ROLES) vars[`--tk-${r}`] = role(r);
  return {
    dark,
    serif,
    vars,
    mermaid: {
      background: "transparent",
      primaryColor: mix(c.surface, accent, 0.22),
      primaryBorderColor: accent,
      primaryTextColor: c.fg,
      secondaryColor: mix(c.surface, c.green, 0.2),
      tertiaryColor: mix(c.surface, c.purple, 0.18),
      lineColor: rgba(c.fg, 0.55),
      textColor: c.fg,
      mainBkg: mix(c.surface, accent, 0.2),
      nodeBorder: accent,
      clusterBkg: rgba(c.fg, 0.04),
      clusterBorder: rgba(c.fg, 0.2),
      noteBkgColor: mix(c.surface, c.yellow, 0.22),
      noteTextColor: c.fg,
      noteBorderColor: c.yellow,
      actorBkg: mix(c.surface, accent, 0.2),
      actorBorder: accent,
      actorTextColor: c.fg,
      signalColor: c.fg,
      signalTextColor: c.fg,
      labelBoxBkgColor: mix(c.surface, accent, 0.2),
      edgeLabelBackground: c.surface,
      fontFamily: "Inter, sans-serif",
      fontSize: "15px",
      darkMode: dark,
    },
  };
}
