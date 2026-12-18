// CrowMD preview runtime. Rust pushes rendered HTML with crowmd.update();
// this file patches only the blocks that changed, renders math and diagrams,
// and keeps scrolling in step with the editor.
(() => {
  "use strict";
  const ASSETS = document.documentElement.dataset.assets;
  const NONCE = document.currentScript ? document.currentScript.nonce : "";
  // Capitals, because headings get lowercase ids from their own text.
  const root = document.getElementById("Page");
  const empty = document.getElementById("Empty");

  const post = (msg) => {
    try {
      window.webkit.messageHandlers.crowmd.postMessage(JSON.stringify(msg));
    } catch (_) { /* not running inside CrowMD */ }
  };

  let theme = { dark: true, serif: true, vars: {}, mermaid: {} };
  let programmatic = 0;
  let themeKey = "";
  const svgCache = new Map();
  let anchors = [];

  // ───────────── patching ─────────────

  const stripPos = (html) => html.replace(/ data-sourcepos="[^"]*"/g, "");

  function syncPositions(kept, fresh) {
    if (fresh.nodeType !== 1) return;
    const sp = fresh.getAttribute("data-sourcepos");
    if (sp) kept.setAttribute("data-sourcepos", sp);
    const a = kept.querySelectorAll("[data-sourcepos]");
    const b = fresh.querySelectorAll("[data-sourcepos]");
    if (a.length === b.length) {
      for (let i = 0; i < a.length; i++) a[i].setAttribute("data-sourcepos", b[i].getAttribute("data-sourcepos"));
    }
  }

  function update(html) {
    const tpl = document.createElement("template");
    tpl.innerHTML = html;
    const fresh = Array.from(tpl.content.childNodes).filter(
      (n) => n.nodeType === 1 || (n.nodeType === 3 && n.textContent.trim() !== "")
    );
    const keys = fresh.map((n) => (n.nodeType === 1 ? stripPos(n.outerHTML) : n.textContent));
    const old = Array.from(root.childNodes);
    const oldKeys = old.map((n) => n.__key);

    let p = 0;
    while (p < old.length && p < fresh.length && oldKeys[p] === keys[p]) p++;
    let s = 0;
    while (
      s < old.length - p &&
      s < fresh.length - p &&
      oldKeys[old.length - 1 - s] === keys[fresh.length - 1 - s]
    ) s++;

    for (let i = 0; i < p; i++) syncPositions(old[i], fresh[i]);
    for (let i = 0; i < s; i++) syncPositions(old[old.length - 1 - i], fresh[fresh.length - 1 - i]);

    const before = old[old.length - s] || null;
    for (let i = p; i < old.length - s; i++) old[i].remove();
    const added = [];
    for (let i = p; i < fresh.length - s; i++) {
      const n = fresh[i];
      n.__key = keys[i];
      root.insertBefore(n, before);
      added.push(n);
    }
    enhance(added);
    empty.hidden = root.childNodes.length > 0;
    collectAnchors();
  }

  // ───────────── enhancement ─────────────

  function within(node, selector) {
    if (node.nodeType !== 1) return [];
    const list = Array.from(node.querySelectorAll(selector));
    if (node.matches(selector)) list.unshift(node);
    return list;
  }

  function enhance(nodes) {
    for (const n of nodes) {
      within(n, "[data-math-style]").forEach(renderMath);
      within(n, "pre").forEach(decorateCode);
      within(n, ".mermaid-block").forEach(renderMermaid);
      within(n, "input[type=checkbox]").forEach(wireTask);
      within(n, "img").forEach((img) => { img.loading = "lazy"; img.decoding = "async"; });
    }
  }

  function renderMath(el) {
    const mj = window.MathJax;
    if (!mj || !mj.tex2svg) {
      // MathJax finishes starting up just after the page loads.
      if (mj && mj.startup && mj.startup.promise) {
        mj.startup.promise.then(() => {
          if (el.isConnected) {
            renderMath(el);
            collectAnchors();
          }
        });
      }
      return;
    }
    const display = el.getAttribute("data-math-style") === "display";
    let target = el;
    if (el.tagName === "CODE" && el.parentElement && el.parentElement.tagName === "PRE") {
      target = document.createElement("div");
      target.className = "math-display";
      const sp = el.parentElement.getAttribute("data-sourcepos");
      if (sp) target.setAttribute("data-sourcepos", sp);
      el.parentElement.replaceWith(target);
    }
    const tex = el.textContent;
    try {
      const node = mj.tex2svg(tex, { display });
      const err = node.querySelector('[data-mml-node="merror"]');
      if (err) throw new Error(err.getAttribute("title") || "TeX error");
      node.setAttribute("title", tex);
      target.replaceChildren(node);
    } catch (e) {
      target.textContent = tex;
      target.classList.add("math-error");
      target.title = String((e && e.message) || e);
    }
  }

  function decorateCode(pre) {
    if (pre.dataset.decorated) return;
    const code = pre.querySelector("code");
    if (!code) return;
    const m = /language-([\w+#.-]+)/.exec(code.className || "");
    if (m && m[1] === "math") return;
    pre.dataset.decorated = "1";
    const bar = document.createElement("div");
    bar.className = "code-bar";
    if (m) {
      const label = document.createElement("span");
      label.className = "code-lang";
      label.textContent = m[1];
      bar.appendChild(label);
    }
    const copy = document.createElement("button");
    copy.className = "code-copy";
    copy.type = "button";
    copy.textContent = "Copy";
    copy.addEventListener("click", (ev) => {
      ev.preventDefault();
      post({ t: "copy", text: code.textContent });
      copy.textContent = "Copied";
      setTimeout(() => (copy.textContent = "Copy"), 1200);
    });
    bar.appendChild(copy);
    pre.prepend(bar);
  }

  function lineOf(el) {
    const host = el.closest("[data-sourcepos]");
    if (!host) return -1;
    return parseInt(host.getAttribute("data-sourcepos"), 10);
  }

  function wireTask(box) {
    box.disabled = false;
    box.addEventListener("click", (ev) => {
      ev.preventDefault();
      const line = lineOf(box);
      if (line > 0) post({ t: "task", line });
    });
  }

  // ───────────── mermaid ─────────────

  let mermaidReady = null;
  let mermaidTheme = "";
  let seq = 0;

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

  async function mermaidFor(key) {
    const m = await loadMermaid();
    if (mermaidTheme !== key) {
      m.initialize({
        startOnLoad: false,
        theme: "base",
        securityLevel: "strict",
        themeVariables: theme.mermaid,
        fontFamily: theme.mermaid.fontFamily,
        flowchart: { curve: "basis", padding: 14 },
        sequence: { mirrorActors: false },
      });
      mermaidTheme = key;
    }
    return m;
  }

  // Diagrams render one at a time: mermaid keeps global state.
  let queue = Promise.resolve();

  function fitDiagram(el) {
    const svg = el.querySelector("svg");
    if (!svg) return;
    const natural = parseFloat(svg.style.maxWidth) || (svg.viewBox.baseVal && svg.viewBox.baseVal.width) || 0;
    if (natural > 0) svg.style.minWidth = Math.round(natural * 0.8) + "px";
  }

  function renderMermaid(el) {
    const src = el.getAttribute("data-src") || "";
    const key = themeKey + "\u0000" + src;
    if (svgCache.has(key)) {
      el.innerHTML = svgCache.get(key);
      fitDiagram(el);
      el.classList.remove("pending");
      return;
    }
    el.classList.add("pending");
    queue = queue.then(async () => {
      if (!el.isConnected) return;
      const id = "mmd-" + ++seq;
      try {
        const m = await mermaidFor(themeKey);
        const { svg } = await m.render(id, src);
        svgCache.set(key, svg);
        if (svgCache.size > 64) svgCache.delete(svgCache.keys().next().value);
        el.innerHTML = svg;
        fitDiagram(el);
      } catch (e) {
        const msg = String((e && (e.str || e.message)) || e).split("\n").slice(0, 6).join("\n");
        el.innerHTML = "";
        const box = document.createElement("div");
        box.className = "mermaid-error";
        const title = document.createElement("strong");
        title.textContent = "This diagram has an error";
        const pre = document.createElement("pre");
        pre.textContent = msg;
        box.append(title, pre);
        el.appendChild(box);
      } finally {
        el.classList.remove("pending");
        const stray = document.getElementById("d" + id);
        if (stray) stray.remove();
      }
      collectAnchors();
      repaint();
    });
  }

  // ───────────── theme ─────────────

  function setTheme(t) {
    theme = t;
    const rs = document.documentElement.style;
    for (const [k, v] of Object.entries(t.vars || {})) rs.setProperty(k, v);
    document.documentElement.classList.toggle("dark", !!t.dark);
    document.body.classList.toggle("serif", !!t.serif);
    document.body.classList.toggle("sans", !t.serif);
    const key = JSON.stringify(t.mermaid || {});
    if (key !== themeKey) {
      themeKey = key;
      root.querySelectorAll(".mermaid-block").forEach(renderMermaid);
    }
    repaint();
    queue.then(repaint);
  }

  // WebKit can leave stale text tiles on a scrolled page after a theme change
  // or a diagram swap; a one-pixel round trip over two frames repaints them.
  let repaintTimer = 0;
  function repaint() {
    clearTimeout(repaintTimer);
    repaintTimer = setTimeout(() => {
      const y = window.scrollY;
      const max = document.documentElement.scrollHeight - window.innerHeight;
      const nudge = y < max ? 1 : -1;
      programmatic = performance.now();
      window.scrollTo(0, y + nudge);
      setTimeout(() => {
        programmatic = performance.now();
        window.scrollTo(0, y);
      }, 34);
    }, 120);
  }

  // ───────────── scroll sync ─────────────

  function collectAnchors() {
    const list = [];
    root.querySelectorAll("[data-sourcepos]").forEach((el) => {
      const sp = el.getAttribute("data-sourcepos");
      const m = /^(\d+):\d+-(\d+):\d+$/.exec(sp);
      if (m) list.push({ el, start: +m[1], end: +m[2] });
    });
    list.sort((a, b) => a.start - b.start);
    anchors = list;
  }

  const topOf = (el) => el.getBoundingClientRect().top + window.scrollY;

  function yForLine(line) {
    if (!anchors.length) return 0;
    let prev = null, next = null;
    for (const a of anchors) {
      if (a.start <= line) prev = a;
      else { next = a; break; }
    }
    if (!prev) return 0;
    const y0 = topOf(prev.el);
    if (line <= prev.end) {
      const h = prev.el.getBoundingClientRect().height;
      const span = Math.max(1, prev.end - prev.start + 1);
      return y0 + ((line - prev.start) / span) * h;
    }
    if (!next) return y0 + prev.el.getBoundingClientRect().height;
    const y1 = topOf(next.el);
    const yEnd = y0 + prev.el.getBoundingClientRect().height;
    const t = (line - prev.end) / Math.max(1, next.start - prev.end);
    return yEnd + t * (y1 - yEnd);
  }

  function lineForY(y) {
    if (!anchors.length) return 1;
    let best = null;
    for (const a of anchors) {
      const top = topOf(a.el);
      if (top <= y + 1) best = { a, top };
      else break;
    }
    if (!best) return 1;
    const { a, top } = best;
    const h = a.el.getBoundingClientRect().height || 1;
    const span = a.end - a.start + 1;
    return a.start + Math.min(1, (y - top) / h) * span;
  }

  let ticking = false;
  const PAD = 24;

  function scrollToLine(line) {
    const y = Math.max(0, yForLine(line) - PAD);
    if (Math.abs(window.scrollY - y) < 1) return;
    programmatic = performance.now();
    window.scrollTo(0, y);
  }

  window.addEventListener("scroll", () => {
    if (performance.now() - programmatic < 120) return;
    if (ticking) return;
    ticking = true;
    requestAnimationFrame(() => {
      ticking = false;
      post({ t: "scroll", line: lineForY(window.scrollY + PAD) });
    });
  }, { passive: true });

  document.addEventListener("dblclick", (ev) => {
    const line = lineOf(ev.target);
    if (line > 0) post({ t: "jump", line });
  });

  window.crowmd = {
    update,
    setTheme,
    scrollToLine,
    setBase(url) {
      const base = document.querySelector("base");
      if (base.getAttribute("href") === url) return;
      base.setAttribute("href", url);
      // The same relative path is another picture now: don't keep the old one.
      root.replaceChildren();
    },
    clear() {
      root.replaceChildren();
      empty.hidden = false;
      anchors = [];
    },
  };
  post({ t: "ready" });
})();
