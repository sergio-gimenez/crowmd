// Vim motions, for hardware keyboards. The ex commands are the desktop's.
import { getCM, Vim, vim } from "@replit/codemirror-vim";

let show = () => {};
let ask = () => {};
let attached = null;
let mode = "normal";

export const extension = () => vim();

export function connect(onMode, onAsk) {
  show = onMode;
  ask = onAsk;
  const ex = (name, short, f) => Vim.defineEx(name, short, (_, params) => f((params.argString || "").trim()));
  ex("write", "w", (arg) => ask(arg ? "save-as" : "save", arg));
  ex("quit", "q", (arg) => ask(arg === "!" ? "close!" : "close"));
  ex("wq", "wq", () => ask("save-close"));
  ex("xit", "x", () => ask("save-close"));
  ex("edit", "e", (arg) => ask("open", arg));
  ex("tabedit", "tabe", (arg) => ask(arg ? "open" : "new", arg));
  ex("tabnew", "tabnew", () => ask("new"));
  Vim.defineAction("nextTab", () => ask("next"));
  Vim.defineAction("prevTab", () => ask("previous"));
  Vim.mapCommand("gt", "action", "nextTab", {}, { context: "normal" });
  Vim.mapCommand("gT", "action", "prevTab", {}, { context: "normal" });
}

/** Follows the mode of the editor on show. */
export function attach(view) {
  const cm = getCM(view);
  if (!cm || cm === attached) return;
  attached = cm;
  mode = "normal";
  show(mode, "");
  let keys = "";
  cm.on("vim-mode-change", (ev) => {
    mode = ev.mode;
    show(mode, "");
  });
  cm.on("vim-keypress", (key) => {
    keys += key;
    show(mode, keys);
  });
  cm.on("vim-command-done", () => {
    keys = "";
    show(mode, "");
  });
}
