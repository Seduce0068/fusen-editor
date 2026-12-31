# ふせん編集室（Fusen Editor） — Phase 1 MVP & Phase 2 Scaffold

一般のWEB小説作者（なろう・カクヨム・Nola・Google Docs 等）向けの **「1話貼るだけ・温度差＆受け流しチェッカー」** リポジトリです。

AI併用執筆で起きやすい **「性格プロンプトの硬直（広義の松本人志現象）」**——たとえば親友が明らかに限界のSOSを出しているのに、普段「中立・非干渉」なキャラが一切殻を破らず日常トーンで受け流し続けてしまう違和感——を、**盲検抽出（LLM）＋決定論的 Hybrid Gate（コード）** で検知し、担当編集者の「付箋メモ」として最大3箇所だけそっと知らせます。

## 設計原則

1. **全文生成・自動リライトはしない**: 作者の文体・リズムを守るため、問いかけと演出ヒント・短いセリフ案2本だけに留めます。
2. **断定せず問いかける**: 意図的なサイコパス描写やギャグのズレを「間違い」と断定しません。
3. **共犯バイアスを構造で断つ**: 監査パスにはキャラの性格設定を一切渡さず（盲検抽出）、決定論的コード側で「深刻度 × 親密さ × 連続受け流し」を判定します。
4. **原稿の非保存・学習利用ゼロ**: Cloudflare Worker プロキシは原稿をDBに一切保存せずメモリ上で中継・即時破棄し、学習オプトアウト保証のあるAPIエンドポイントのみを呼び出します。

## ディレクトリ構成

- `src/`: ゼロ依存 Rust コア（決定論的 `[T1]`..`[TN]` ターン分割器、1対1 JSON バリデータ、Hybrid Gate、8ケース回帰ベンチマーク、`bench-long` 長文スモーク検証）
- `tests/edge_cases.rs`: 空文字/全角空白・CRLF/空行混在・括弧入れ子・600字チャンク境界・壊れたJSON耐性・evaluate_episodeゲート抑止/反復/上限を検証する統合テスト（19件）
- `web/index.html`: Cloudflare Pages 向けの単一ファイル静的 Web UI（モバイル対応、外部CDNゼロ、オフライン体験デモ／プロキシ／BYOK 切替、`hint_source` バッジ、任意 Turnstile トークン送信、受け流しループ体験サンプル、`#text=` フラグメント受信）
- `worker/`: Cloudflare Workers エッジプロキシ（`POST /api/check`、ステートレス中継・`RATE_LIMIT_KV` 無料枠・任意 Turnstile 検証・動的付箋＋テンプレフォールバック）と `worker/test/worker.test.ts`（Node.js 26 `node:test` ユニットテスト 23件）
- `docs/deploy.md`: Cloudflare Workers / Pages / KV / Turnstile 本番デプロイ手順、`curl` 疎通確認、スマホ実機 UX チェックリスト
- `extension/`: Phase 2 向け最小権限 Manifest V3 ブラウザ拡張スキャフォールド（外部 `fetch` なし、選択範囲を `#text=` フラグメントのみで Web UI へ引き渡し）と `extension/test/validate.test.mjs`（10件）
- `.github/workflows/`: `rust-test` CI（Node.js 26 固定で Rust・拡張機能・Worker テストと構文チェックを実行）および `secret-scan / betterleaks`

## ローカル検証

### Rust コア

```bash
cargo test               # 単体12件 + 統合19件（合計31件）
cargo run                # 8ケース回帰ベンチマーク（TP=4 TN=4 FP=0 FN=0）
cargo run -- bench-long  # 約4,000字の会話＋地の文混合テキスト前処理スモーク検証
```

### Worker & ブラウザ拡張（Node.js 26 LTS）

外部依存なし・ビルド不要で Node.js 26 のネイティブ TypeScript 実行と `node:test` を使用します。

```bash
node --test extension/test/validate.test.mjs worker/test/worker.test.ts  # 拡張10件 + Worker 23件（合計33件）
node -e "import('./worker/src/index.ts').then(m => { if (typeof m.default?.fetch !== 'function') process.exit(1); })"
```

## 本番デプロイ（Cloudflare Pages + Workers）

詳細な手順・設定値リファレンス・`RATE_LIMIT_KV` / `TURNSTILE_SECRET_KEY` 設定・スマホ実機チェックリストは [docs/deploy.md](docs/deploy.md) を参照してください。

### クイックスタート

```bash
cd worker
wrangler kv namespace create RATE_LIMIT_KV
wrangler secret put LLM_API_KEY
# 任意: wrangler secret put TURNSTILE_SECRET_KEY
wrangler deploy
```

静的フロントエンドはリポジトリルートから `wrangler pages deploy web --project-name=fusen-editor` で公開できます。API キー未設定でも `web/index.html` 単体の「オフライン体験デモ」で即座に動作を確認できます。

## ブラウザ拡張機能（Phase 2）

なろう・カクヨム・Nola・Google Docs での選択範囲を右クリックで Web UI へ渡す最小ラッパーの導入手順は [extension/README.md](extension/README.md) を参照してください。

## ライセンス

MIT
