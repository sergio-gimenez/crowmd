// Find and replace, above the text.
import {
  closeSearchPanel, findNext, findPrevious, getSearchQuery, replaceAll, replaceNext, search, SearchQuery, setSearchQuery,
} from "@codemirror/search";
import { runScopeHandlers } from "@codemirror/view";

const MAX = 999;

function button(label, text, run) {
  const b = document.createElement("button");
  b.type = "button";
  b.textContent = text;
  b.title = label;
  b.setAttribute("aria-label", label);
  // Keeps the focus, and with it the keyboard, where it is.
  b.addEventListener("mousedown", (ev) => ev.preventDefault());
  b.addEventListener("click", run);
  return b;
}

function field(label) {
  const i = document.createElement("input");
  i.placeholder = label;
  i.setAttribute("aria-label", label);
  i.setAttribute("autocapitalize", "off");
  i.setAttribute("autocorrect", "off");
  i.spellcheck = false;
  i.enterKeyHint = "search";
  return i;
}

function panel(view) {
  const find = field("Find");
  find.setAttribute("main-field", "true");
  const replace = field("Replace with");
  const count = document.createElement("span");
  count.className = "count";

  const commit = () => {
    const query = new SearchQuery({ search: find.value, replace: replace.value, literal: true });
    if (!query.eq(getSearchQuery(view.state))) view.dispatch({ effects: setSearchQuery.of(query) });
  };
  const recount = () => {
    const query = getSearchQuery(view.state);
    if (!query.valid) {
      count.textContent = "";
      return;
    }
    const { from, to } = view.state.selection.main;
    let n = 0;
    let at = 0;
    const cursor = query.getCursor(view.state);
    for (let r = cursor.next(); !r.done && n < MAX; r = cursor.next()) {
      n++;
      if (r.value.from === from && r.value.to === to) at = n;
    }
    count.textContent = n === 0 ? "None" : `${at || "–"} / ${n === MAX ? `${MAX}+` : n}`;
  };

  const row = (...items) => {
    const r = document.createElement("div");
    r.className = "find-row";
    r.append(...items);
    return r;
  };
  const dom = document.createElement("div");
  dom.className = "find";
  dom.append(
    row(
      find,
      count,
      button("Previous match", "↑", () => findPrevious(view)),
      button("Next match", "↓", () => findNext(view)),
      button("Close", "✕", () => {
        closeSearchPanel(view);
        view.focus();
      })
    ),
    row(
      replace,
      button("Replace this match", "Replace", () => replaceNext(view)),
      button("Replace every match", "All", () => replaceAll(view))
    )
  );
  find.addEventListener("input", commit);
  replace.addEventListener("input", commit);
  dom.addEventListener("keydown", (ev) => {
    if (runScopeHandlers(view, ev, "search-panel")) {
      ev.preventDefault();
    } else if (ev.key === "Enter") {
      ev.preventDefault();
      commit();
      if (ev.target === replace) replaceNext(view);
      else (ev.shiftKey ? findPrevious : findNext)(view);
    }
  });

  const sync = () => {
    const q = getSearchQuery(view.state);
    if (q.search !== find.value) find.value = q.search;
    if (q.replace !== replace.value) replace.value = q.replace;
  };
  sync();
  return {
    dom,
    top: true,
    mount() {
      find.select();
      recount();
    },
    update(u) {
      const query = u.transactions.some((tr) => tr.effects.some((e) => e.is(setSearchQuery)));
      if (query) sync();
      if (query || u.docChanged || u.selectionSet) recount();
    },
  };
}

export const finder = search({ top: true, literal: true, createPanel: panel });
