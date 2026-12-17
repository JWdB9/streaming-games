// Streaming Games Bridge, page part. Runs in your own Stripchat room page
// (stripchat.com/<you>, logged in as that model; if the login can't be read, the open room). It reads the chat that the page
// already receives from Stripchat over its own websocket and hands it to relay.js,
// which passes it to Streaming Games. It reads only; it never sends anything to Stripchat.
(() => {
  if (window.__sgPage) return;
  window.__sgPage = true;

  const lower = (s) => String(s || "").toLowerCase();
  const post = (ev) => window.postMessage({ __sgbridge: 1, site: "sc", ev }, location.origin);
  const room = () => location.pathname.split("/")[1] || "";
  const me = { name: "" };
  // Your own room (the logged-in model's), or the open room when the login can't be read.
  const active = () => !!room() && (!me.name || lower(me.name) === lower(room()));

  // ---- Listen to the page's own websocket ----
  const Native = window.WebSocket;
  class Watched extends Native {
    constructor(...args) {
      super(...args);
      this.addEventListener("message", (e) => {
        try {
          if (typeof e.data === "string" && active()) frame(e.data);
        } catch {}
      });
    }
  }
  window.WebSocket = Watched;

  // Centrifugo frames, one JSON object per line.
  function frame(text) {
    for (const line of text.split("\n")) {
      if (line[0] !== "{") continue;
      let f;
      try { f = JSON.parse(line); } catch { continue; }
      let ch = "", d = null;
      if (f.push && f.push.channel) { ch = f.push.channel; d = f.push.pub && f.push.pub.data; }
      else if (f.result && f.result.channel) { ch = f.result.channel; d = f.result.data && f.result.data.data; }
      if (ch && d && ch.split(/[:@#]/)[0] === "newChatMessage") chat(d);
    }
  }

  function chat(d) {
    const m = d.message || {};
    const u = m.userData || {};
    const det = m.details || {};
    const user = u.username || (u.guestId != null ? "Guest #" + Math.abs(u.guestId) : "");
    if (m.type === "text" && det.body) post({ t: "chat", user, text: String(det.body) });
    else if (m.type === "tip") post({ t: "tip", user, amount: Number(det.amount) || 0, text: det.body || "" });
  }

  // ---- Who is logged in (once), and a hello every 20 seconds while your room is open ----
  async function whoAmI() {
    const q = new URLSearchParams({
      timezoneOffset: String(new Date().getTimezoneOffset()),
      requestPath: "/" + room(),
      uniq: Math.random().toString(36).slice(2, 18),
    });
    const r = await fetch("/api/front/v3/config/initial?" + q, { credentials: "include" });
    if (!r.ok) return;
    const j = await r.json();
    const c = (j && j.initial && j.initial.client) || {};
    me.name = (c.user && c.user.username) || "";
  }

  async function tick() {
    try {
      if (!me.name) await whoAmI();
    } catch {}
    // Tells Streaming Games which room this tab shows and who is logged in.
    if (room()) post({ t: "hello", room: room(), me: me.name, own: active() });
  }
  setTimeout(tick, 3000);
  setInterval(tick, 20000);
})();
