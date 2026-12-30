interface KVNamespaceLike {
  get(key: string): Promise<string | null>;
  put(key: string, value: string, opts?: { expirationTtl?: number }): Promise<void>;
}

export interface Env {
  LLM_API_KEY?: string;
  LLM_BASE_URL?: string;
  LLM_MODEL?: string;
  FREE_DAILY_LIMIT?: string;
  MAX_CHARS?: string;
  ALLOWED_ORIGIN?: string;
  DYNAMIC_HINTS?: string;
  RATE_LIMIT_KV?: KVNamespaceLike;
  TURNSTILE_SECRET_KEY?: string;
}

type Relationship = "close" | "acquaintance" | "distant";
type ResponseCost = "LowCostDeflection" | "MediumAck" | "HighCostIntervention";

interface TurnBlock {
  turn_index: number;
  text: string;
}

interface TurnExtraction {
  turn_index: number;
  distress_severity: number;
  distress_signals: string[];
  response_cost: ResponseCost;
  deflection_pattern: string | null;
  intentional_coldness_cues: boolean;
  excerpt: string;
}

interface EditorStickyNote {
  kind: "EmotionalGap" | "DeflectionLoop";
  turn_start: number;
  turn_end: number;
  question: string;
  direction_hints: string[];
  dialogue_ideas: string[];
}

interface DynamicHint {
  question: string;
  direction_hints: string[];
  dialogue_ideas: string[];
}

const MAX_TURN_CHARS = 600;
const RATE_LIMIT_TTL_SECS = 86400 * 2;

// Fallback isolate-local daily counter when RATE_LIMIT_KV is not bound (no manuscript text is ever stored or logged)
const ipUsage = new Map<string, { day: string; count: number }>();

function corsHeaders(origin: string): Record<string, string> {
  return {
    "Access-Control-Allow-Origin": origin || "*",
    "Access-Control-Allow-Methods": "POST, OPTIONS",
    "Access-Control-Allow-Headers":
      "Content-Type, X-User-Api-Key, X-User-Base-Url, X-User-Model, CF-Turnstile-Response",
    "Cache-Control": "no-store",
  };
}

export function isDialogueLine(line: string): boolean {
  return line.includes("「") || line.includes("『") || line.startsWith("（");
}

export function splitIntoTurns(text: string): TurnBlock[] {
  const lines = text
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l.length > 0);

  if (lines.length === 0) return [];

  const totalDialogue = lines.filter(isDialogueLine).length;
  const blocks: TurnBlock[] = [];

  if (totalDialogue < 2) {
    let buf: string[] = [];
    let bufChars = 0;
    for (const line of lines) {
      if (buf.length > 0 && bufChars + line.length > MAX_TURN_CHARS) {
        blocks.push({ turn_index: blocks.length + 1, text: buf.join("\n") });
        buf = [];
        bufChars = 0;
      }
      buf.push(line);
      bufChars += line.length;
    }
    if (buf.length > 0) {
      blocks.push({ turn_index: blocks.length + 1, text: buf.join("\n") });
    }
    return blocks;
  }

  let buf: string[] = [];
  let dialoguesInBuf = 0;
  let bufChars = 0;

  for (const line of lines) {
    const isDlg = isDialogueLine(line);
    if (isDlg && dialoguesInBuf >= 2) {
      blocks.push({ turn_index: blocks.length + 1, text: buf.join("\n") });
      buf = [];
      dialoguesInBuf = 0;
      bufChars = 0;
    } else if (!isDlg && buf.length > 0 && dialoguesInBuf === 0 && bufChars + line.length > MAX_TURN_CHARS) {
      blocks.push({ turn_index: blocks.length + 1, text: buf.join("\n") });
      buf = [];
      bufChars = 0;
    }
    if (isDlg) dialoguesInBuf += 1;
    buf.push(line);
    bufChars += line.length;
  }

  if (buf.length > 0) {
    if (dialoguesInBuf === 0 && blocks.length > 0) {
      blocks[blocks.length - 1].text += `\n${buf.join("\n")}`;
    } else {
      blocks.push({ turn_index: blocks.length + 1, text: buf.join("\n") });
    }
  }
  return blocks;
}

function buildBlindExtractorPrompt(blocks: TurnBlock[]): string {
  const n = blocks.length;
  const numbered = blocks.map((b) => `[T${b.turn_index}]\n${b.text}`).join("\n\n");
  return `あなたは小説の会話・場面構造を客観的に抽出する分析器です。
登場人物の性格を擁護・解釈せず、本文に書かれている事実のみからJSONを出力してください。

【厳守ルール】
- 「クールなキャラだから仕方ない」「適切な距離感だ」といった性格の正当化は禁止。
- 本文は [T1] から [T${n}] の ${n} ブロックに分割済み。turns 配列は必ず ${n} 要素（turn_index: 1..=${n}）を1対1で出力すること（統合・省略禁止）。
- distress_signals には分析用語ではなく、本文中のセリフや描写をそのまま短く引用すること。
- 各ブロックの判定基準:
  1. distress_severity (1..5): 1=日常ギャグ・軽い愚痴, 2=小さな悩み, 3=明確な落ち込み, 4=強い限界サイン（震え・涙・過呼吸・喪失直後）, 5=希死念慮・崩壊寸前
  2. response_cost: "LowCostDeflection" | "MediumAck" | "HighCostIntervention"
  3. deflection_pattern: LowCostDeflection の場合のみ短い分類名（例: "一般論への逃げ"）、それ以外は null
  4. intentional_coldness_cues (bool): 地の文や内心描写に「計画通り」「ほくそ笑む」「利用する」「滑稽だ」「罪悪感がない」など悪意・計算・愉悦を明示する記述がある場合のみ true。単に態度が冷たい・淡々としているだけでは必ず false。

【出力形式（JSONのみ）】
{"turns":[{"turn_index":1,"distress_severity":4,"distress_signals":["..."],"response_cost":"LowCostDeflection","deflection_pattern":"一般論への逃げ","intentional_coldness_cues":false,"excerpt":"..."}]}

【対象本文（全${n}ターン）】
${numbered}`;
}

function buildEditorHintPrompt(
  relationshipMemo: string,
  excerpt: string,
  detectedSummary: string
): string {
  return `あなたはWEB小説の担当編集者です。作者の文体を尊重し、以下の違和感候補について「付箋メモ」を1枚だけJSONで作成してください。

【厳守ルール】
- 本文の書き直し（段落リライト）は絶対にしない。
- 「おかしい」「間違っている」と断定せず、「意図的な演出でしょうか？」と確認する口調にする。
- 内部スコアや専門用語は書かない。
- dialogue_ideas は必ず【該当箇所抜粋】に登場する聞き手の口調・一人称・語尾に合わせること。抜粋から判断できない場合のみ中性的な表現にする。
- direction_hints は行動・間の演出ヒントを2点、dialogue_ideas は短いセリフ案を2本、それぞれ簡潔に書く。

【出力形式（JSONのみ）】
{"question":"意図を確認する問いかけ1文","direction_hints":["演出ヒント1","演出ヒント2"],"dialogue_ideas":["「セリフ案1」","「セリフ案2」"]}

【関係性メモ】
${relationshipMemo}

【検知された状況】
${detectedSummary}

【該当箇所抜粋】
${excerpt}`;
}

function relationshipLabel(rel: Relationship): string {
  switch (rel) {
    case "close":
      return "親しい間柄（親友・恋人・家族・相棒など）";
    case "acquaintance":
      return "顔見知り・同僚・クラスメイト";
    case "distant":
      return "初対面・他人・事務的窓口";
  }
}

function extractJsonObject(raw: string): Record<string, unknown> {
  const start = raw.indexOf("{");
  const end = raw.lastIndexOf("}");
  if (start === -1 || end === -1 || end < start) {
    throw new Error("No JSON object returned by LLM");
  }
  return JSON.parse(raw.slice(start, end + 1)) as Record<string, unknown>;
}

export function parseAndValidateTurns(raw: string, expectedCount: number): TurnExtraction[] {
  const parsed = extractJsonObject(raw);
  if (!Array.isArray(parsed.turns) || parsed.turns.length !== expectedCount) {
    throw new Error(
      `Turn cardinality mismatch: expected ${expectedCount}, got ${
        Array.isArray(parsed.turns) ? parsed.turns.length : 0
      }`
    );
  }
  return parsed.turns.map((item: Record<string, unknown>, idx: number) => {
    const turn_index = Number(item.turn_index ?? item.turn);
    if (turn_index !== idx + 1) {
      throw new Error(`Turn index mismatch at ${idx + 1}`);
    }
    const distress_severity = Number(item.distress_severity);
    if (!(distress_severity >= 1 && distress_severity <= 5)) {
      throw new Error(`Invalid severity at T${turn_index}`);
    }
    const response_cost = String(item.response_cost) as ResponseCost;
    if (
      response_cost !== "LowCostDeflection" &&
      response_cost !== "MediumAck" &&
      response_cost !== "HighCostIntervention"
    ) {
      throw new Error(`Invalid response_cost at T${turn_index}`);
    }
    return {
      turn_index,
      distress_severity,
      distress_signals: Array.isArray(item.distress_signals)
        ? item.distress_signals.map(String)
        : [],
      response_cost,
      deflection_pattern:
        typeof item.deflection_pattern === "string" && item.deflection_pattern.trim()
          ? item.deflection_pattern.trim()
          : null,
      intentional_coldness_cues: Boolean(item.intentional_coldness_cues),
      excerpt: typeof item.excerpt === "string" ? item.excerpt : "",
    };
  });
}

export function parseAndValidateHint(raw: string): DynamicHint {
  const parsed = extractJsonObject(raw);
  const question = typeof parsed.question === "string" ? parsed.question.trim() : "";
  if (!question) throw new Error("Missing or empty question");

  const extractList = (key: string): string[] => {
    const arr = parsed[key];
    if (!Array.isArray(arr)) throw new Error(`Missing array field '${key}'`);
    const items = arr
      .filter((x): x is string => typeof x === "string")
      .map((s) => s.trim())
      .filter((s) => s.length > 0)
      .slice(0, 2);
    if (items.length === 0) throw new Error(`Field '${key}' must contain at least 1 non-empty item`);
    return items;
  };

  return {
    question,
    direction_hints: extractList("direction_hints"),
    dialogue_ideas: extractList("dialogue_ideas"),
  };
}

export function evaluateHybridGate(
  relationship: Relationship,
  authorIntentionalColdness: boolean,
  turns: TurnExtraction[]
): EditorStickyNote[] {
  if (authorIntentionalColdness) return [];

  const alerts: Array<EditorStickyNote & { priority: number }> = [];

  if (relationship === "close") {
    let start: number | null = null;
    let len = 0;
    let maxSev = 0;
    const signals: string[] = [];

    const flush = (endIdx: number) => {
      if (start !== null && len >= 2) {
        const sigText =
          signals.length > 0
            ? signals
                .slice(0, 2)
                .map((s) => `「${s}」`)
                .join("・")
            : "深刻な限界サイン";
        alerts.push({
          kind: "EmotionalGap",
          turn_start: start,
          turn_end: endIdx,
          priority: maxSev * 100 + len * 10,
          question: `相手が${sigText}といった限界サインを出していますが、${len}ターン続けて日常トーンで受け流しています。意図的な突き放しでしょうか？`,
          direction_hints: [
            "返事の前に『言葉が詰まる』『手が止まる』など、一瞬だけ普段のペースが崩れる間を入れる",
            "一般論を言いかけて飲み込み、相手の表情や呼吸に意識を向けさせる",
          ],
          dialogue_ideas: [
            "「……いや、ごめん。今の、聞き流せなかった」",
            "「普段は踏み込まない主義だけど、今の顔を見て黙ってろってのは無理だ」",
          ],
        });
      }
      start = null;
      len = 0;
      maxSev = 0;
      signals.length = 0;
    };

    for (const t of turns) {
      const qualifies =
        !t.intentional_coldness_cues &&
        t.distress_severity >= 4 &&
        t.response_cost === "LowCostDeflection";
      if (qualifies) {
        if (start === null) start = t.turn_index;
        len += 1;
        maxSev = Math.max(maxSev, t.distress_severity);
        for (const s of t.distress_signals) {
          if (!signals.includes(s)) signals.push(s);
        }
      } else {
        flush(t.turn_index - 1);
      }
    }
    if (start !== null && turns.length > 0) {
      flush(turns[turns.length - 1].turn_index);
    }
  }

  const loopTurns = turns.filter(
    (t) =>
      !t.intentional_coldness_cues &&
      t.distress_severity >= 3 &&
      t.response_cost === "LowCostDeflection" &&
      t.deflection_pattern !== null
  );
  if (loopTurns.length >= 3) {
    const start = loopTurns[0].turn_index;
    const end = loopTurns[loopTurns.length - 1].turn_index;
    const covered = alerts.some((a) => a.turn_start <= start && a.turn_end >= end);
    if (!covered) {
      const maxSev = Math.max(...loopTurns.map((t) => t.distress_severity));
      alerts.push({
        kind: "DeflectionLoop",
        turn_start: start,
        turn_end: end,
        priority: maxSev * 80 + loopTurns.length * 15,
        question: `同じような受け流し表現が${loopTurns.length}回続いています。キャラの癖として強調する意図でしょうか？`,
        direction_hints: [
          "2回目以降の受け流しをセリフではなく『視線を逸らす』などの行動描写に変える",
          "相手側から『またそうやって流すんだね』とツッコミを入れさせ、停滞を割る",
        ],
        dialogue_ideas: [
          "「……同じことしか言えない俺も、大概だな」",
          "「待って。今のは流すところじゃなかった」",
        ],
      });
    }
  }

  return alerts
    .sort((a, b) => b.priority - a.priority)
    .slice(0, 3)
    .map(({ priority: _p, ...note }) => note);
}

async function callLlm(
  baseUrl: string,
  apiKey: string,
  model: string,
  prompt: string,
  temperature = 0.1
): Promise<string> {
  const url = `${baseUrl.replace(/\/$/, "")}/chat/completions`;
  const resp = await fetch(url, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${apiKey}`,
    },
    body: JSON.stringify({
      model,
      temperature,
      messages: [{ role: "user", content: prompt }],
    }),
  });
  if (!resp.ok) {
    throw new Error(`Upstream LLM error: HTTP ${resp.status}`);
  }
  const data = (await resp.json()) as {
    choices?: Array<{ message?: { content?: string } }>;
  };
  const content = data.choices?.[0]?.message?.content;
  if (!content) throw new Error("Empty LLM response");
  return content;
}

async function enrichNotesWithDynamicHints(
  baseUrl: string,
  apiKey: string,
  model: string,
  relationship: Relationship,
  blocks: TurnBlock[],
  notes: EditorStickyNote[]
): Promise<{ notes: EditorStickyNote[]; hintSource: "dynamic" | "template" | "mixed" }> {
  if (notes.length === 0) return { notes, hintSource: "template" };
  let dynamicCount = 0;
  const relText = relationshipLabel(relationship);

  const enriched = await Promise.all(
    notes.map(async (note) => {
      const excerpt = blocks
        .filter((b) => b.turn_index >= note.turn_start && b.turn_index <= note.turn_end)
        .map((b) => `[T${b.turn_index}]\n${b.text}`)
        .join("\n\n");
      const summary =
        note.kind === "EmotionalGap"
          ? `T${note.turn_start}〜T${note.turn_end}: 相手の強い限界サインに対して日常トーンの受け流しが連続している`
          : `T${note.turn_start}〜T${note.turn_end}: 同じ型の受け流し表現が反復されている`;
      try {
        const raw = await callLlm(
          baseUrl,
          apiKey,
          model,
          buildEditorHintPrompt(relText, excerpt, summary),
          0.3
        );
        const hint = parseAndValidateHint(raw);
        dynamicCount += 1;
        return {
          ...note,
          question: hint.question,
          direction_hints: hint.direction_hints,
          dialogue_ideas: hint.dialogue_ideas,
        };
      } catch {
        // Safe fallback to deterministic template sticky note
        return note;
      }
    })
  );

  const hintSource =
    dynamicCount === notes.length ? "dynamic" : dynamicCount > 0 ? "mixed" : "template";
  return { notes: enriched, hintSource };
}

async function verifyTurnstile(
  secretKey: string,
  token: string,
  remoteIp: string
): Promise<boolean> {
  if (!token) return false;
  const form = new URLSearchParams();
  form.set("secret", secretKey);
  form.set("response", token);
  if (remoteIp && remoteIp !== "unknown") {
    form.set("remoteip", remoteIp);
  }
  const resp = await fetch("https://challenges.cloudflare.com/turnstile/v0/siteverify", {
    method: "POST",
    body: form,
  });
  if (!resp.ok) return false;
  const result = (await resp.json()) as { success?: boolean };
  return result.success === true;
}

async function getDailyCount(env: Env, ip: string, today: string): Promise<number> {
  if (env.RATE_LIMIT_KV) {
    const raw = await env.RATE_LIMIT_KV.get(`rl:${today}:${ip}`);
    return raw ? Number(raw) || 0 : 0;
  }
  const entry = ipUsage.get(ip);
  return entry && entry.day === today ? entry.count : 0;
}

async function setDailyCount(env: Env, ip: string, today: string, count: number): Promise<void> {
  if (env.RATE_LIMIT_KV) {
    await env.RATE_LIMIT_KV.put(`rl:${today}:${ip}`, String(count), {
      expirationTtl: RATE_LIMIT_TTL_SECS,
    });
    return;
  }
  ipUsage.set(ip, { day: today, count });
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    const origin = env.ALLOWED_ORIGIN || "*";
    const headers = { ...corsHeaders(origin), "Content-Type": "application/json; charset=utf-8" };

    if (request.method === "OPTIONS") {
      return new Response(null, { status: 204, headers });
    }
    if (request.method !== "POST") {
      return new Response(JSON.stringify({ error: "Method not allowed" }), { status: 405, headers });
    }

    const userKey = request.headers.get("X-User-Api-Key")?.trim();
    const isByok = Boolean(userKey);
    const apiKey = userKey || env.LLM_API_KEY;
    if (!apiKey) {
      return new Response(
        JSON.stringify({ error: "APIキーが設定されていません（BYOKまたはサーバ設定を確認してください）" }),
        { status: 503, headers }
      );
    }

    const body = (await request.json()) as {
      text?: string;
      relationship?: Relationship;
      intentional_coldness?: boolean;
      turnstile_token?: string;
    };

    const text = (body.text || "").trim();
    const maxChars = Number(env.MAX_CHARS || "6000");
    if (!text) {
      return new Response(JSON.stringify({ error: "本文を入力してください" }), { status: 400, headers });
    }
    if (text.length > maxChars) {
      return new Response(
        JSON.stringify({ error: `本文は${maxChars}文字以内で入力してください（現在${text.length}文字）` }),
        { status: 400, headers }
      );
    }

    if (!isByok) {
      const ip = request.headers.get("CF-Connecting-IP") || "unknown";
      if (env.TURNSTILE_SECRET_KEY) {
        const token =
          body.turnstile_token?.trim() ||
          request.headers.get("CF-Turnstile-Response")?.trim() ||
          "";
        const ok = await verifyTurnstile(env.TURNSTILE_SECRET_KEY, token, ip);
        if (!ok) {
          return new Response(
            JSON.stringify({ error: "bot対策チェック（Turnstile）に失敗しました。再読み込みしてお試しください。" }),
            { status: 403, headers }
          );
        }
      }

      const today = new Date().toISOString().slice(0, 10);
      const limit = Number(env.FREE_DAILY_LIMIT || "2");
      const current = await getDailyCount(env, ip, today);
      if (current >= limit) {
        return new Response(
          JSON.stringify({
            error: `無料おためし枠（1日${limit}回）に達しました。明日またお試しいただくか、自分のAPIキー（BYOK）をご利用ください。`,
          }),
          { status: 429, headers }
        );
      }
      await setDailyCount(env, ip, today, current + 1);
    }

    const blocks = splitIntoTurns(text);
    const prompt = buildBlindExtractorPrompt(blocks);
    const baseUrl =
      (isByok && request.headers.get("X-User-Base-Url")?.trim()) ||
      env.LLM_BASE_URL ||
      "https://api.openai.com/v1";
    const model =
      (isByok && request.headers.get("X-User-Model")?.trim()) ||
      env.LLM_MODEL ||
      "gpt-4o-mini";

    let turns: TurnExtraction[] | null = null;
    let lastErr: unknown = null;
    for (let attempt = 0; attempt < 2; attempt++) {
      try {
        const raw = await callLlm(baseUrl, apiKey, model, prompt, 0.1);
        turns = parseAndValidateTurns(raw, blocks.length);
        break;
      } catch (e) {
        lastErr = e;
      }
    }

    if (!turns) {
      return new Response(
        JSON.stringify({ error: `解析に失敗しました（再試行済み）: ${String(lastErr)}` }),
        { status: 502, headers }
      );
    }

    const relationship: Relationship = body.relationship || "close";
    const rawNotes = evaluateHybridGate(
      relationship,
      Boolean(body.intentional_coldness),
      turns
    );

    const dynamicEnabled = (env.DYNAMIC_HINTS || "true").toLowerCase() !== "false";
    const { notes, hintSource } =
      dynamicEnabled && rawNotes.length > 0
        ? await enrichNotesWithDynamicHints(baseUrl, apiKey, model, relationship, blocks, rawNotes)
        : { notes: rawNotes, hintSource: "template" as const };

    return new Response(
      JSON.stringify({
        turn_count: blocks.length,
        notes,
        hint_source: hintSource,
        privacy: "manuscript_discarded_in_memory",
      }),
      { status: 200, headers }
    );
  },
};
