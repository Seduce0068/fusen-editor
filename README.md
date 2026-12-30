# ふせん編集室（Fusen Editor） — Phase 1 MVP

一般のWEB小説作者（なろう・カクヨム・Nola・Google Docs 等）向けの **「1話貼るだけ・温度差＆受け流しチェッカー」** 試作リポジトリです。

AI併用執筆で起きやすい **「性格プロンプトの硬直（広義の松本人志現象）」**——たとえば親友が明らかに限界のSOSを出しているのに、普段「中立・非干渉」なキャラが一切殻を破らず日常トーンで受け流し続けてしまう違和感——を、**盲検抽出（LLM）＋決定論的 Hybrid Gate（コード）** で検知し、担当編集者の「付箋メモ」として最大3箇所だけそっと知らせます。

## 設計原則

1. **全文生成・自動リライトはしない**: 作者の文体・リズムを守るため、問いかけと演出ヒント・短いセリフ案2本だけに留めます。
2. **断定せず問いかける**: 意図的なサイコパス描写やギャグのズレを「間違い」と断定しません。
3. **共犯バイアスを構造で断つ**: 監査パスにはキャラの性格設定を一切渡さず（盲検抽出）、決定論的コード側で「深刻度 × 親密さ × 連続受け流し」を判定します。
4. **原稿の非保存・学習利用ゼロ**: Cloudflare Worker プロキシは原稿をDBに一切保存せずメモリ上で中継・即時破棄し、学習オプトアウト保証のあるAPIエンドポイントのみを呼び出します。

## ディレクトリ構成

- `src/`: ゼロ依存 Rust コア（決定論的 `[T1]`..`[TN]` ターン分割器、1対1 JSON バリデータ、Hybrid Gate、8ケース回帰ベンチマーク）
- `web/index.html`: Cloudflare Pages 向けの単一ファイル静的 Web UI（モバイル対応、外部CDNゼロ、オフライン体験デモ／エッジプロキシ／BYOK 切替対応）
- `worker/`: Cloudflare Workers エッジプロキシ（`POST /api/check`、ステートレス中継・1日無料枠レート制限・1対1ターン検証＆1回自動リトライ）

## ローカル検証（Rust コア）

```bash
cargo test
cargo run
```

## デプロイ（Cloudflare Pages + Workers）

### 1. Worker（エッジプロキシ）

```bash
cd worker
wrangler secret put LLM_API_KEY
# 任意: wrangler secret put LLM_BASE_URL (既定: https://api.openai.com/v1)
# 任意: wrangler secret put LLM_MODEL (既定: gpt-4o-mini 等、学習オフ保証エンドポイント)
wrangler deploy
```

### 2. Pages（静的フロントエンド）

`web/` ディレクトリを Cloudflare Pages へデプロイし、UI 上のエンドポイント設定（または同一オリジンルート `/api/check`）で Worker と接続します。API キー未設定でもブラウザ単体の「オフライン体験デモ」で即座に動作を確認できます。

## ライセンス

MIT
