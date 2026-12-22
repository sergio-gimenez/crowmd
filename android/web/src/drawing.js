// Math and diagrams for Write mode. MathJax and Mermaid load when a note
// first needs them.

const scripts = new Map();

function load(src) {
  if (!scripts.has(src)) {
    scripts.set(src, new Promise((resolve, reject) => {
      const s = document.createElement("script");
      s.src = src;
      s.onload = resolve;
      s.onerror = () => {
        scripts.delete(src);
        reject(new Error(`${src} could not be loaded`));
      };
      document.head.append(s);
    }));
  }
  return scripts.get(src);
}

/** A cache that forgets what was used longest ago. */
class Recent extends Map {
  constructor(max) {
    super();
    this.max = max;
  }
  get(key) {
    const v = super.get(key);
    if (v !== undefined) {
      super.delete(key);
      super.set(key, v);
    }
    return v;
  }
  set(key, v) {
    super.set(key, v);
    if (this.size > this.max) this.delete(this.keys().next().value);
    return this;
  }
}

const formulas = new Recent(600);

async function mathJax() {
  window.MathJax ??= {
    svg: { fontCache: "local" },
    options: { enableMenu: false, enableAssistiveMml: false },
    startup: { typeset: false },
  };
  await load("/web/mathjax/tex-svg-full.js");
  await window.MathJax.startup.promise;
  return window.MathJax;
}

/** Draws into `el`, at once if this formula was drawn before. */
export function drawMath(el, tex, display, done) {
  const key = (display ? "D" : "I") + tex;
  const put = ({ node, error }) => {
    el.classList.toggle("math-error", !!error);
    if (node) el.replaceChildren(node.cloneNode(true));
    else {
      el.textContent = tex;
      el.title = error;
    }
  };
  const hit = formulas.get(key);
  if (hit) return put(hit);
  el.textContent = tex;
  mathJax()
    .then((mj) => {
      let result = formulas.get(key);
      if (!result) {
        try {
          const node = mj.tex2svg(tex, { display });
          const err = node.querySelector('[data-mml-node="merror"]');
          result = err ? { error: err.getAttribute("title") || "TeX error" } : { node };
        } catch (e) {
          result = { error: String(e?.message || e) };
        }
        formulas.set(key, result);
      }
      put(result);
      done?.();
    })
    .catch((e) => {
      put({ error: String(e.message || e) });
      done?.();
    });
}

const diagrams = new Recent(48);
let look = {};
let lookKey = "";
let initialized = "";
let seq = 0;
// Mermaid keeps global state, so diagrams take turns.
let queue = Promise.resolve();

export function setDiagramTheme(theme) {
  look = theme;
  lookKey = JSON.stringify(theme);
}

export const diagramTheme = () => lookKey;

export function drawDiagram(el, src, done) {
  const key = lookKey + "\0" + src;
  const put = ({ svg, error }) => {
    el.classList.remove("pending");
    if (svg) {
      el.innerHTML = svg;
      return;
    }
    const box = document.createElement("div");
    box.className = "mermaid-error";
    const title = document.createElement("strong");
    title.textContent = "This diagram has an error";
    const pre = document.createElement("pre");
    pre.textContent = error;
    box.append(title, pre);
    el.replaceChildren(box);
  };
  const hit = diagrams.get(key);
  if (hit) return put(hit);
  el.classList.add("pending");
  queue = queue.then(async () => {
    let result = diagrams.get(key);
    if (!result) {
      const id = `w${++seq}`;
      try {
        await load("/web/mermaid/mermaid.min.js");
        if (initialized !== lookKey) {
          window.mermaid.initialize({
            startOnLoad: false,
            theme: "base",
            securityLevel: "strict",
            themeVariables: look,
            fontFamily: look.fontFamily,
            flowchart: { curve: "basis", padding: 14 },
            sequence: { mirrorActors: false },
          });
          initialized = lookKey;
        }
        result = { svg: (await window.mermaid.render(id, src)).svg };
      } catch (e) {
        result = { error: String(e?.str || e?.message || e).split("\n").slice(0, 6).join("\n") };
      } finally {
        document.getElementById("d" + id)?.remove();
      }
      diagrams.set(key, result);
    }
    put(result);
    done?.();
  });
}
