const $ = (id) => document.getElementById(id);
chrome.storage.local.get({ port: 47822, key: "" }).then((s) => {
  $("port").value = s.port;
  $("key").value = s.key;
});
function showState() {
  chrome.runtime.sendMessage("state").then((s) => ($("state").textContent = s || "")).catch(() => {});
}
$("save").onclick = async () => {
  await chrome.storage.local.set({ port: Number($("port").value) || 47822, key: $("key").value.trim() });
  $("state").textContent = "Saved, connecting…";
  setTimeout(showState, 1500);
};
showState();
