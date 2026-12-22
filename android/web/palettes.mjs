// Reads the color schemes out of the desktop app's src/palette.rs.

const COLORS = 26;

function colors(block) {
  const out = {};
  for (const [, key, some, plain, none] of block.matchAll(/(\w+): (?:Some\("(#[0-9a-f]{6})"\)|"(#[0-9a-f]{6})"|(None)),/g)) {
    out[key.replace(/_$/, "")] = none ? null : some || plain;
  }
  if (Object.keys(out).length !== COLORS) throw new Error(`palette.rs: read ${Object.keys(out).length} colors, not ${COLORS}`);
  return out;
}

export function parsePalettes(rust) {
  const list = [];
  const table = rust.slice(rust.indexOf("pub static PALETTES"));
  const re = /Palette \{\s*id: "([^"]+)",\s*name: "([^"]+)",\s*light: Colors \{([^}]*)\},\s*dark: Colors \{([^}]*)\},/g;
  for (const [, id, name, light, dark] of table.matchAll(re)) {
    list.push({ id, name, light: colors(light), dark: colors(dark) });
  }
  const expected = Number(/PALETTES: \[Palette; (\d+)\]/.exec(rust)?.[1]);
  if (list.length !== expected) throw new Error(`palette.rs: read ${list.length} schemes, not ${expected}`);
  return list;
}
