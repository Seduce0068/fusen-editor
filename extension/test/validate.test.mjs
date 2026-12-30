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
