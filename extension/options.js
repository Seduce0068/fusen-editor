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

const inputEl = document.getElementById("targetUrl");
const saveBtn = document.getElementById("saveBtn");
const statusEl = document.getElementById("status");

function setStatus(message, isError) {
  statusEl.textContent = message;
  statusEl.style.color = isError ? "#7d231d" : "#1f4d36";
}

chrome.storage.sync.get({ targetUrl: "" }, (items) => {
  inputEl.value = items.targetUrl || "";
});

saveBtn.addEventListener("click", () => {
  const val = inputEl.value.trim();
  if (!isValidTargetUrl(val)) {
    setStatus("https:// または http://localhost の有効な URL を入力してください。", true);
    return;
  }
  chrome.storage.sync.set({ targetUrl: val }, () => {
    setStatus("保存しました。", false);
  });
});
