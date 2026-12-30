const MENU_ID = "fusen-editor-send-selection";
const MAX_CHARS = 6000;

function isValidTargetUrl(raw) {
  if (!raw || typeof raw !== "string") return false;
  try {
    const u = new URL(raw.trim());
    if (u.protocol === "https:") return true;
    if (u.protocol === "http:" && (u.hostname === "localhost" || u.hostname === "127.0.0.1")) {
      return true;
    }
    return false;
  } catch {
    return false;
  }
}

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.removeAll(() => {
    chrome.contextMenus.create({
      id: MENU_ID,
      title: "「ふせん編集室」で選択範囲をチェック",
      contexts: ["selection"]
    });
  });
});

async function readSelectionText(tabId, fallbackText) {
  if (fallbackText && fallbackText.trim()) return fallbackText;
  try {
    const results = await chrome.scripting.executeScript({
      target: { tabId },
      func: () => (window.getSelection ? String(window.getSelection()) : "")
    });
    const value = results && results[0] ? results[0].result : "";
    return typeof value === "string" ? value : "";
  } catch {
    return "";
  }
}

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId !== MENU_ID || !tab || typeof tab.id !== "number") return;

  const { targetUrl } = await chrome.storage.sync.get({ targetUrl: "" });
  if (!isValidTargetUrl(targetUrl)) {
    chrome.runtime.openOptionsPage();
    return;
  }

  const rawText = await readSelectionText(tab.id, info.selectionText);
  const trimmed = rawText.trim().slice(0, MAX_CHARS);
  if (!trimmed) return;

  // Send draft text strictly via URL fragment (#text=...) so it never hits server logs or Referer headers
  const base = targetUrl.trim().split("#")[0];
  const destination = `${base}#text=${encodeURIComponent(trimmed)}`;
  await chrome.tabs.create({ url: destination });
});
