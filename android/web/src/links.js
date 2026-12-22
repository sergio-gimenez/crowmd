// A small "Open" button over the link the cursor is in, since a tap on a
// link in the editor is for editing it.
import { syntaxTree } from "@codemirror/language";
import { StateField } from "@codemirror/state";
import { showTooltip } from "@codemirror/view";
import { linkUrl } from "./analysis.js";

/** The link around a position: { from, url }, or null. */
export function linkAt(state, pos) {
  for (const side of [-1, 1]) {
    for (let n = syntaxTree(state).resolveInner(pos, side); n; n = n.parent) {
      if (/^(Link|Autolink)$/.test(n.name) || (n.name === "URL" && !/^(Link|Autolink|Image|LinkReference)$/.test(n.parent?.name))) {
        const url = linkUrl(n, state.doc);
        if (url) return { from: n.from, url };
      }
    }
  }
  return null;
}

export const linkButton = (open) => {
  const at = (state) => {
    const { main } = state.selection;
    const link = main.empty ? linkAt(state, main.head) : null;
    // "[](https://)" was just made: nothing to open yet.
    if (!link || /^https?:\/\/$/.test(link.url)) return null;
    return {
      pos: link.from,
      above: true,
      url: link.url,
      create() {
        const dom = document.createElement("button");
        dom.type = "button";
        dom.className = "open-link";
        dom.textContent = "Open link";
        dom.addEventListener("mousedown", (ev) => ev.preventDefault());
        dom.addEventListener("click", () => open(link.url));
        return { dom };
      },
    };
  };
  return StateField.define({
    create: at,
    update(value, tr) {
      if (!tr.docChanged && !tr.selection) return value;
      const next = at(tr.state);
      return next && value && next.pos === value.pos && next.url === value.url ? value : next;
    },
    provide: (f) => showTooltip.from(f),
  });
};
