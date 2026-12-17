// Streaming Games Bridge: passes what page.js reads from your own room page to the
// extension's background worker, which sends it to Streaming Games on this PC.
window.addEventListener("message", (e) => {
  if (e.source !== window || e.origin !== location.origin || !e.data || e.data.__sgbridge !== 1) return;
  try {
    chrome.runtime.sendMessage({ page: true, site: e.data.site, ev: e.data.ev }).catch(() => {});
  } catch {}
});
