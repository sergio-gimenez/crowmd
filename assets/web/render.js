// CrowMD's off-screen renderer for Write mode.
//
// Math: MathJax lays formulas out as SVG whose glyphs are plain paths; the
// editor reads that SVG and draws it as vector shapes. Diagrams: Mermaid
// draws into the page and the editor takes a snapshot of it.
(() => {
  "use strict";
  const ASSETS = document.documentElement.dataset.assets;
  const NONCE = document.currentScript ? document.currentScript.nonce : "";
  const out = document.getElementById("out");
  let mermaidReady = null;
  let mermaidKey = "";
  let seq = 0;

  // Converts formulas in one round trip. Each item is [tex, display];
  // each answer is {svg} or {error}.
  window.crowmdMath = async (items) => {
    await MathJax.startup.promise;
    return JSON.stringify(
      items.map(([tex, display]) => {
        try {
          const node = MathJax.tex2svg(tex, { display: !!display });
          const err = node.querySelector('[data-mml-node="merror"]');
          if (err) return { error: err.getAttribute("title") || err.textContent || "TeX error" };
          const svg = node.querySelector("svg");
          return svg ? { svg: new XMLSerializer().serializeToString(svg) } : { error: "no output" };
        } catch (e) {
          return { error: String((e && e.message) || e) };
        }
      })
    );
  };

  function loadMermaid() {
    if (window.mermaid) return Promise.resolve(window.mermaid);
    if (!mermaidReady) {
      mermaidReady = new Promise((resolve, reject) => {
        const s = document.createElement("script");
        s.src = ASSETS + "/mermaid/mermaid.min.js";
        s.nonce = NONCE;
        s.onload = () => resolve(window.mermaid);
        s.onerror = () => reject(new Error("Mermaid could not be loaded"));
        document.head.appendChild(s);
      });
    }
    return mermaidReady;
  }

  window.crowmdDiagram = async (src, themeJson, maxWidth) => {
    const theme = JSON.parse(themeJson || "{}");
    const rs = document.documentElement.style;
    for (const [k, v] of Object.entries(theme.vars || {})) rs.setProperty(k, v);
    out.style.maxWidth = maxWidth + "px";
    out.replaceChildren();
    const m = await loadMermaid();
    const key = JSON.stringify(theme.mermaid || {});
    if (key !== mermaidKey) {
      m.initialize({
        startOnLoad: false,
        theme: "base",
        securityLevel: "strict",
        themeVariables: theme.mermaid,
        fontFamily: (theme.mermaid || {}).fontFamily,
        flowchart: { curve: "basis", padding: 14, useMaxWidth: false },
        sequence: { mirrorActors: false, useMaxWidth: false },
      });
      mermaidKey = key;
    }
    const id = "r" + ++seq;
    try {
      const { svg } = await m.render(id, src);
      out.innerHTML = svg;
    } finally {
      const stray = document.getElementById("d" + id);
      if (stray) stray.remove();
    }
    const svgEl = out.querySelector("svg");
    if (svgEl) {
      const w = parseFloat(svgEl.getAttribute("width")) || svgEl.getBoundingClientRect().width;
      if (w > maxWidth) {
        const h = parseFloat(svgEl.getAttribute("height")) || svgEl.getBoundingClientRect().height;
        svgEl.setAttribute("width", maxWidth);
        svgEl.setAttribute("height", Math.round((h * maxWidth) / w));
      }
    }
    // The view is never on screen, so animation frames may not come: wait
    // on timers, and give fonts a bounded time to load.
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
    if (document.fonts) await Promise.race([document.fonts.ready, sleep(400)]);
    await sleep(30);
    const r = out.getBoundingClientRect();
    return JSON.stringify({ w: Math.ceil(r.width), h: Math.ceil(r.height) });
  };
})();
