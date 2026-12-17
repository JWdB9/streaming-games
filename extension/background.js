// Streaming Games Bridge: keeps a websocket open to Streaming Games on this PC
// (127.0.0.1 only) and passes on the chat that page.js reads in your Stripchat room tab.

let ws = null;
let state = "Not connected";

function setState(s) {
  state = s;
}

async function settings() {
  const s = await chrome.storage.local.get({ port: 47822, key: "" });
  return { port: Number(s.port) || 47822, key: String(s.key || "") };
}

async function connect() {
  if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) return;
  const { port, key } = await settings();
  if (!key) {
    setState("Paste the key from Streaming Games → Controls → Stripchat");
    return;
  }
  try {
    ws = new WebSocket(`ws://127.0.0.1:${port}/?key=${encodeURIComponent(key)}`);
  } catch (e) {
    setState("Cannot connect: " + e.message);
    return;
  }
  ws.onopen = () => setState("Connected to Streaming Games");
  ws.onclose = () => {
    setState("Streaming Games is not reading Stripchat (or the key is wrong)");
    ws = null;
    setTimeout(connect, 5000);
  };
  ws.onerror = () => {};
  ws.onmessage = (ev) => {
    let m;
    try { m = JSON.parse(ev.data); } catch { return; }
    if (m.kind === "ping") ws.send(JSON.stringify({ kind: "pong" }));
  };
}

// Wakes the worker regularly so it reconnects after Chrome puts it to sleep.
chrome.alarms.create("keepalive", { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener(() => connect());
chrome.runtime.onStartup.addListener(connect);
chrome.runtime.onInstalled.addListener(connect);
chrome.storage.onChanged.addListener((c, area) => {
  if (area === "local" && (c.key || c.port)) {
    if (ws) ws.close();
    else connect();
  }
});
chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (msg === "state") {
    reply(state);
    return;
  }
  if (msg && msg.page && sender.tab) {
    if (ws && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify({ kind: "event", site: msg.site, ev: msg.ev }));
    else connect();
  }
});
connect();
