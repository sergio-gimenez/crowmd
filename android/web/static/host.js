// Stands in for WebKitGTK around preview.js, which is the desktop's as it is:
// its messages go to the page that holds the preview.
(() => {
  "use strict";
  const post = (msg) => window.parent.postMessage(msg, location.origin);
  window.webkit = { messageHandlers: { crowmd: { postMessage: post } } };
  window.MathJax = {
    svg: { fontCache: "local" },
    options: { enableMenu: false, enableAssistiveMml: false },
    startup: { typeset: false },
  };
  document.addEventListener("click", (ev) => {
    const a = ev.target.closest && ev.target.closest("a[href]");
    if (!a) return;
    ev.preventDefault();
    const href = a.getAttribute("href");
    if (href.startsWith("#")) {
      let id = href.slice(1);
      try {
        id = decodeURIComponent(id);
      } catch (_) { /* as written */ }
      const el = document.getElementById(id);
      if (el) el.scrollIntoView({ block: "start" });
      return;
    }
    post(JSON.stringify({ t: "link", url: href }));
  });
})();
