import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const extDir = path.resolve(__dirname, "..");

function readExt(file) {
  return fs.readFileSync(path.join(extDir, file), "utf8");
}

function loadBackgroundWithMockChrome(initialTargetUrl, selectionText) {
  let menuListener = null;
  let installedListener = null;
  const createdMenus = [];
  const createdTabs = [];
  let openedOptions = false;

  const chromeMock = {
    runtime: {
      onInstalled: {
        addListener(fn) {
          installedListener = fn;
        }
      },
      openOptionsPage() {
        openedOptions = true;
      }
    },
    contextMenus: {
      removeAll(cb) {
        createdMenus.length = 0;
        if (cb) cb();
      },
      create(opts) {
        createdMenus.push(opts);
      },
      onClicked: {
        addListener(fn) {
          menuListener = fn;
        }
      }
    },
    storage: {
      sync: {
        async get() {
          return { targetUrl: initialTargetUrl };
        }
      }
    },
    scripting: {
      async executeScript() {
        return [{ result: selectionText }];
      }
    },
    tabs: {
      async create(opts) {
        createdTabs.push(opts);
      }
    }
  };

  const context = vm.createContext({ chrome: chromeMock, URL, encodeURIComponent, console });
  vm.runInContext(readExt("background.js"), context, { filename: "background.js" });

  return {
    installedListener,
    menuListener,
    createdMenus,
    createdTabs,
    get openedOptions() {
      return openedOptions;
    }
  };
}

test("manifest.json uses Manifest V3 and minimum permissions only", () => {
  const manifest = JSON.parse(readExt("manifest.json"));
  assert.equal(manifest.manifest_version, 3);
  const allowed = new Set(["contextMenus", "activeTab", "scripting", "storage"]);
  for (const perm of manifest.permissions || []) {
    assert.ok(allowed.has(perm), `unexpected permission: ${perm}`);
  }
  assert.equal(manifest.host_permissions, undefined);
});

test("extension source contains no innerHTML, fetch, or <all_urls>", () => {
  for (const file of ["manifest.json", "background.js", "options.html", "options.js"]) {
    const content = readExt(file);
    assert.doesNotMatch(content, /innerHTML/, `${file} must not use innerHTML`);
    assert.doesNotMatch(content, /\bfetch\s*\(/, `${file} must not call fetch()`);
    assert.doesNotMatch(content, /<all_urls>/, `${file} must not request <all_urls>`);
  }
});

test("background.js registers selection context menu on install", () => {
  const env = loadBackgroundWithMockChrome("https://example.pages.dev/", "");
  assert.equal(typeof env.installedListener, "function");
  env.installedListener();
  assert.equal(env.createdMenus.length, 1);
  assert.deepEqual(Array.from(env.createdMenus[0].contexts), ["selection"]);
});

test("background.js opens options page when targetUrl is empty or insecure http", async () => {
  for (const badUrl of ["", "http://evil.example/", "javascript:alert(1)"]) {
    const env = loadBackgroundWithMockChrome(badUrl, "「もう限界だ」");
    await env.menuListener({ menuItemId: "fusen-editor-send-selection", selectionText: "「もう限界だ」" }, { id: 1 });
    assert.equal(env.openedOptions, true, `expected options page for ${badUrl}`);
    assert.equal(env.createdTabs.length, 0);
  }
});

test("background.js forwards selection via URL fragment (#text=) and caps at 6000 chars", async () => {
  const longText = "あ".repeat(6500);
  const env = loadBackgroundWithMockChrome("https://example.pages.dev/#stale", longText);
  await env.menuListener({ menuItemId: "fusen-editor-send-selection", selectionText: longText }, { id: 1 });

  assert.equal(env.openedOptions, false);
  assert.equal(env.createdTabs.length, 1);
  const url = env.createdTabs[0].url;
  assert.ok(url.startsWith("https://example.pages.dev/#text="), `unexpected url: ${url.slice(0, 64)}`);
  assert.ok(!url.includes("?text="), "must never put draft text in query string");
  const decoded = decodeURIComponent(url.split("#text=")[1]);
  assert.equal(decoded.length, 6000);
});

test("background.js allows localhost http URL for local testing", async () => {
  const env = loadBackgroundWithMockChrome("http://localhost:8788/", "テスト");
  await env.menuListener({ menuItemId: "fusen-editor-send-selection", selectionText: "テスト" }, { id: 7 });
  assert.equal(env.createdTabs.length, 1);
  assert.equal(env.createdTabs[0].url, `http://localhost:8788/#text=${encodeURIComponent("テスト")}`);
});

test("background.js falls back to executeScript when info.selectionText is empty", async () => {
  const env = loadBackgroundWithMockChrome("http://127.0.0.1:8788/", "  「大丈夫」  ");
  await env.menuListener({ menuItemId: "fusen-editor-send-selection", selectionText: "" }, { id: 9 });
  assert.equal(env.openedOptions, false);
  assert.equal(env.createdTabs.length, 1);
  assert.equal(env.createdTabs[0].url, `http://127.0.0.1:8788/#text=${encodeURIComponent("「大丈夫」")}`);
});

test("background.js ignores unrelated menuItemId and whitespace-only selection", async () => {
  const env1 = loadBackgroundWithMockChrome("https://example.pages.dev/", "本文");
  await env1.menuListener({ menuItemId: "other-menu-id", selectionText: "本文" }, { id: 1 });
  assert.equal(env1.createdTabs.length, 0);
  assert.equal(env1.openedOptions, false);

  const env2 = loadBackgroundWithMockChrome("https://example.pages.dev/", "   \n\t  ");
  await env2.menuListener({ menuItemId: "fusen-editor-send-selection", selectionText: "   " }, { id: 2 });
  assert.equal(env2.createdTabs.length, 0);
  assert.equal(env2.openedOptions, false);
});

function loadOptionsWithMockChrome(initialTargetUrl = "") {
  const inputEl = { value: "" };
  const statusEl = { textContent: "", style: { color: "" } };
  let clickListener = null;
  const saveBtn = {
    addEventListener(event, fn) {
      if (event === "click") clickListener = fn;
    },
  };
  const saved = [];
  const chrome = {
    storage: {
      sync: {
        get(_defaults, cb) {
          cb({ targetUrl: initialTargetUrl });
        },
        set(obj, cb) {
          saved.push(obj);
          if (cb) cb();
        },
      },
    },
  };
  const document = {
    getElementById(id) {
      if (id === "targetUrl") return inputEl;
      if (id === "saveBtn") return saveBtn;
      if (id === "status") return statusEl;
      return null;
    },
  };
  const code = fs.readFileSync(path.join(extDir, "options.js"), "utf8");
  vm.runInNewContext(code, { chrome, document, URL });
  return { inputEl, statusEl, clickListener, saved };
}

test("options.js loads saved URL and rejects invalid or insecure values", () => {
  const env = loadOptionsWithMockChrome("https://fusen.example.pages.dev/");
  assert.equal(env.inputEl.value, "https://fusen.example.pages.dev/");

  for (const bad of ["", "   ", "http://example.com/", "javascript:alert(1)", "not-a-url"]) {
    env.inputEl.value = bad;
    env.clickListener();
    assert.equal(env.saved.length, 0, `should reject: ${bad}`);
    assert.equal(env.statusEl.style.color, "#7d231d");
    assert.match(env.statusEl.textContent, /有効な URL/);
  }
});

test("options.js saves valid https and localhost/127.0.0.1 URLs", () => {
  const env = loadOptionsWithMockChrome("");
  for (const good of [
    "  https://fusen.example.pages.dev/  ",
    "http://localhost:8788/",
    "http://127.0.0.1:8788/",
  ]) {
    env.inputEl.value = good;
    env.clickListener();
    assert.equal(env.statusEl.style.color, "#1f4d36");
    assert.equal(env.statusEl.textContent, "保存しました。");
  }
  assert.deepEqual(env.saved.map((x) => x.targetUrl), [
    "https://fusen.example.pages.dev/",
    "http://localhost:8788/",
    "http://127.0.0.1:8788/",
  ]);
});
