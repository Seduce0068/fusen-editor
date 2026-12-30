# Cloudflare 本番デプロイ＆実機検証手順（Task 3）

本手順書は、`fusen-editor` の Cloudflare Workers（API プロキシ）と Cloudflare Pages（静的 Web UI）を本番公開し、スマホ実機で 3,000〜5,000 字原稿のレイテンシ・UX を検証するためのチェックリストです。

## 前提条件

- Cloudflare アカウントおよび `wrangler` CLI（ログイン済み: `wrangler login`）
- 学習オプトアウト保証のある OpenAI 互換 API キー（原稿を学習データに利用しない契約・エンドポイントのみ使用）
- Node.js 22+（Worker TypeScript 検証用）、Rust stable（長文スモーク検証用）

## 1. Workers（エッジプロキシ）デプロイ

```bash
cd worker

# 1) KV ネームスペースを作成（無料枠の永続化）
wrangler kv namespace create RATE_LIMIT_KV
```

出力された `id` を `worker/wrangler.toml` の `[[kv_namespaces]]` コメント解除欄へ記入します。

```toml
[[kv_namespaces]]
binding = "RATE_LIMIT_KV"
id = "<出力されたKV_NAMESPACE_ID>"
```

続いて、必須シークレットと任意シークレットを設定します。

```bash
# 必須: 上流 LLM API キー（学習オフ保証エンドポイント）
wrangler secret put LLM_API_KEY

# 任意: Turnstile を有効化する場合（設定時は非 BYOK リクエストで fail-closed）
wrangler secret put TURNSTILE_SECRET_KEY
```

本番 CORS を Pages のオリジンに絞る場合、`worker/wrangler.toml` の `ALLOWED_ORIGIN` を変更します（例: `"https://<project>.pages.dev"`）。

```bash
# デプロイ
wrangler deploy
```

### 設定値リファレンス

| 変数 / シークレット | 既定値 | 説明 |
| --- | --- | --- |
| `LLM_API_KEY` (secret) | 必須 | 上流 LLM API キー（未設定時は HTTP 503） |
| `LLM_BASE_URL` | `https://api.openai.com/v1` | OpenAI 互換エンドポイント URL |
| `LLM_MODEL` | `gpt-4o-mini` | 1段目（盲検抽出）および2段目（動的付箋）モデル |
| `FREE_DAILY_LIMIT` | `2` | 非 BYOK・IP あたり1日の無料枠回数 |
| `MAX_CHARS` | `6000` | 原稿テキスト上限文字数 |
| `DYNAMIC_HINTS` | `true` | `false` にすると2段目動的付箋を無効化しテンプレ固定 |
| `ALLOWED_ORIGIN` | `*` | 本番時は Pages オリジンへ限定推奨 |
| `RATE_LIMIT_KV` (binding) | 未バインド | 未バインド時は isolate ローカル `Map` にフォールバック |
| `TURNSTILE_SECRET_KEY` (secret) | 未設定 | 設定時は `turnstile_token` / `CF-Turnstile-Response` 必須（fail-closed） |

## 2. Pages（静的 Web UI）デプロイ

```bash
# リポジトリルートから実行
wrangler pages deploy web --project-name=fusen-editor
```

同一オリジンで `/api/check` を中継したい場合は、Pages Functions または Custom Domain の Workers Route（`https://<domain>/api/check` → `fusen-editor-api`）を設定します。別オリジン運用する場合は、UI の「接続先・APIキー設定」にあるプロキシ URL を Worker URL に指定します。

### 任意: Turnstile ウィジェットの設置

既定の `web/index.html` は外部 CDN ゼロです。bot 対策を有効化する運用者のみ、`<head>` に公式 Turnstile スクリプトを読み込み、取得トークンを `window.__FUSEN_TURNSTILE_TOKEN__` または `[name="cf-turnstile-response"]` 要素へ渡す構成にしてください。`web/index.html` 側はそのまま自動で送信します。

## 3. 長文スモーク検証（3,000〜5,000 字）

### A. ローカル前処理ベンチマーク（Rust コア）

```bash
cargo run -- bench-long
```

約 4,000 字の会話＋地の文混合テキストを生成し、ターン分割数・1対1インデックス整合性・プロンプト長・所要時間（ms）を検証します。

### B. 本番エンドポイント疎通確認（例: `curl`）

```bash
curl -sS -X POST "https://<your-worker-url>/api/check" \
  -H "Content-Type: application/json" \
  -d '{
    "text": "「……もう限界なんだ」Bの声は掠れていた。\n「なるほど。人それぞれだからね」Aはスマホを見た。\n「本当に壊れそうなんだ」Bの目から涙がこぼれた。\n「まあ、個人の問題だからね」Aは淡々と答えた。",
    "relationship": "close",
    "intentional_coldness": false
  }'
```

確認ポイント:
- `turn_count` が分割ブロック数と一致すること
- `hint_source` が `dynamic`（またはフォールバック時に `mixed` / `template`）で返ること
- `privacy` が `"manuscript_discarded_in_memory"` であること
- 3 回目の非 BYOK リクエストが `HTTP 429` を返すこと（`FREE_DAILY_LIMIT = "2"` の場合）
- `TURNSTILE_SECRET_KEY` 設定時にトークンなしリクエストが `HTTP 403` を返すこと

## 4. スマホ実機 UX チェックリスト

- [ ] 3,000〜5,000 字を貼り付けたときに文字数カウンタが正しく更新され、5,000 字超で警告色になる
- [ ] 「本文をクリア」ボタンで本文と結果表示が即座にリセットされる
- [ ] 付箋カードが横スクロールなしで読みやすく表示される
- [ ] `hint_source` バッジと確認ブロック数が表示される
- [ ] エラー時（`403` / `429` / `502` / `503`）に次の操作案内が表示される
- [ ] `#text=...` フラグメント付き URL で開いたとき、本文が自動入力されアドレスバーからハッシュが即座に消える

## 5. 運用・ロールバック手順

### Workers の直前バージョン確認・ロールバック

```bash
cd worker
wrangler deployments list
wrangler rollback <deployment-id>
```

### `RATE_LIMIT_KV` の無料枠キー確認

キーは `rl:YYYY-MM-DD:<client-id>`（UTC 日付・TTL 付き）で保持されます。原稿本文は一切保存しません。

```bash
cd worker
wrangler kv key list --binding=RATE_LIMIT_KV --prefix="rl:"
```

### Pages の再デプロイ / 巻き戻し

Cloudflare Dashboard → Workers & Pages → `fusen-editor` → Deployments から過去デプロイを選択して **Rollback to this deployment** を実行するか、対象コミットで再実行します。

```bash
wrangler pages deploy web --project-name=fusen-editor
```

### シークレットローテーション

```bash
cd worker
wrangler secret put LLM_API_KEY
# 任意: Turnstile を有効化している場合
wrangler secret put TURNSTILE_SECRET_KEY
```

### 本番設定の注意事項

- 実際の Cloudflare アカウントログイン・KV 作成・API キー設定・有料プラン課金は手動で実施してください（リポジトリ内にはシークレットを含めません）。
