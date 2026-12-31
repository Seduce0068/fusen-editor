# ふせん編集室 ブラウザ拡張機能（Phase 2 スキャフォールド）

小説家になろう・カクヨム・Nola・Google Docs などで選択した原稿テキストを、右クリック1回で「ふせん編集室」Web UI へ渡すための最小 Manifest V3 拡張機能です。

## プライバシー・権限設計

- **権限最小化**: `contextMenus` / `activeTab` / `scripting` / `storage` のみ（`<all_urls>` や常駐ホスト権限は要求しません）
- **外部通信ゼロ**: 拡張機能本体は `fetch` などの通信を行わず、設定済みの Web UI タブを開くだけです
- **ログ非残留**: 原稿テキストはクエリ文字列（`?text=`）ではなく URL フラグメント（`#text=`）で渡し、Web UI 側で読み込み直後に `history.replaceState` で消去します
- **上限**: 最大 6,000 文字で自動的に切り詰めます

## 導入手順（開発者モード）

1. Chrome / Edge で `chrome://extensions`（Edge は `edge://extensions`）を開く
2. 「デベロッパー モード」を有効にする
3. 「パッケージ化されていない拡張機能を読み込む」からこの `extension/` ディレクトリを選択する
4. 拡張機能のオプション画面を開き、デプロイ済みの `ふせん編集室` Web UI URL（`https://...` または `http://localhost:...`）を保存する

## 使い方

1. 執筆画面でチェックしたい1話（またはシーン）を範囲選択する
2. 右クリック → **「ふせん編集室」で選択範囲をチェック** を選ぶ
3. 開いたタブに本文が自動入力されるので、関係性を選んで実行する

※ Google Docs のキャンバス描画モードでは `window.getSelection()` が空になる場合があります。その場合はコピーして Web UI へ貼り付けてください。

## テスト

`node:test` を用いたユニットテスト・静的検証（10件）を以下で実行できます。

```sh
node --test extension/test/validate.test.mjs
```

- `manifest.json` の Manifest V3・最小権限チェック
- `innerHTML` / `fetch` / `<all_urls>` 不使用の静的検査
- `background.js` のメニュー登録、HTTPS / `localhost` URL 検証、`#text=` フラグメント転送・6,000 文字上限・`executeScript` フォールバック検証
