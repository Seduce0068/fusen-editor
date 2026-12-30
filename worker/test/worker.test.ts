import { describe, it, afterEach } from "node:test";
import assert from "node:assert/strict";
import worker, {
  isDialogueLine,
  splitIntoTurns,
  parseAndValidateTurns,
  parseAndValidateHint,
  evaluateHybridGate,
  type Env,
} from "../src/index.ts";

const originalFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = originalFetch;
});

describe("isDialogueLine", () => {
  it("detects Japanese dialogue and inner monologue lines", () => {
    assert.equal(isDialogueLine("「大丈夫だよ」"), true);
    assert.equal(isDialogueLine("『了解した』と彼女は言った"), true);
    assert.equal(isDialogueLine("（まだ言うべきではない）"), true);
    assert.equal(isDialogueLine("雨が窓を叩いていた。"), false);
  });
});

describe("splitIntoTurns", () => {
  it("returns empty array for blank input", () => {
    assert.deepEqual(splitIntoTurns("  \n\r\n  "), []);
  });

  it("chunks narration-only input by MAX_TURN_CHARS (600)", () => {
    const longPara = "あ".repeat(350);
    const turns = splitIntoTurns(`${longPara}\n${longPara}`);
    assert.equal(turns.length, 2);
    assert.equal(turns[0].turn_index, 1);
    assert.equal(turns[1].turn_index, 2);
  });

  it("groups up to 2 dialogue lines per turn and merges trailing narration", () => {
    const text = [
      "静かな部屋だった。",
      "「今日は無理だ」",
      "「そうか、仕方ないな」",
      "「もう限界なんだ」",
      "「まあ、気楽に行こうぜ」",
      "時計の針だけが響いた。",
    ].join("\n");
    const turns = splitIntoTurns(text);
    assert.equal(turns.length, 2);
    assert.equal(turns[0].turn_index, 1);
    assert.match(turns[0].text, /静かな部屋/);
    assert.equal(turns[1].turn_index, 2);
    assert.match(turns[1].text, /時計の針/);
  });
});

describe("parseAndValidateTurns", () => {
  it("extracts JSON from markdown fences and accepts 'turn' fallback key", () => {
    const raw =
      '```json\n{"turns":[{"turn":1,"distress_severity":4,"distress_signals":["震える"],"response_cost":"LowCostDeflection","deflection_pattern":"一般論への逃げ","intentional_coldness_cues":false,"excerpt":"..."}]}\n```';
    const turns = parseAndValidateTurns(raw, 1);
    assert.equal(turns.length, 1);
    assert.equal(turns[0].turn_index, 1);
    assert.equal(turns[0].distress_severity, 4);
    assert.deepEqual(turns[0].distress_signals, ["震える"]);
    assert.equal(turns[0].deflection_pattern, "一般論への逃げ");
  });

  it("throws on cardinality mismatch, index mismatch, invalid severity, and invalid cost", () => {
    assert.throws(() => parseAndValidateTurns('{"turns":[]}', 1), /cardinality mismatch/i);
    assert.throws(
      () =>
        parseAndValidateTurns(
          '{"turns":[{"turn_index":2,"distress_severity":3,"response_cost":"MediumAck"}]}',
          1
        ),
      /index mismatch/i
    );
    assert.throws(
      () =>
        parseAndValidateTurns(
          '{"turns":[{"turn_index":1,"distress_severity":6,"response_cost":"MediumAck"}]}',
          1
        ),
      /Invalid severity/i
    );
    assert.throws(
      () =>
        parseAndValidateTurns(
          '{"turns":[{"turn_index":1,"distress_severity":3,"response_cost":"Unknown"}]}',
          1
        ),
      /Invalid response_cost/i
    );
  });
});

describe("parseAndValidateHint", () => {
  it("validates fields, trims whitespace, and caps lists at 2 items", () => {
    const raw = JSON.stringify({
      question: "  意図的な演出でしょうか？  ",
      direction_hints: ["ヒント1", "  ", "ヒント2", "ヒント3"],
      dialogue_ideas: ["「案1」", "「案2」", "「案3」"],
    });
    const hint = parseAndValidateHint(raw);
    assert.equal(hint.question, "意図的な演出でしょうか？");
    assert.deepEqual(hint.direction_hints, ["ヒント1", "ヒント2"]);
    assert.deepEqual(hint.dialogue_ideas, ["「案1」", "「案2」"]);
  });

  it("rejects empty question or empty hint arrays", () => {
    assert.throws(
      () => parseAndValidateHint('{"question":" ","direction_hints":["a"],"dialogue_ideas":["b"]}'),
      /question/i
    );
    assert.throws(
      () => parseAndValidateHint('{"question":"ok?","direction_hints":[],"dialogue_ideas":["b"]}'),
      /direction_hints/i
    );
  });
});

describe("evaluateHybridGate", () => {
  const highDeflect = (idx: number, cues = false) => ({
    turn_index: idx,
    distress_severity: 4,
    distress_signals: [`サイン${idx}`],
    response_cost: "LowCostDeflection" as const,
    deflection_pattern: "一般論への逃げ",
    intentional_coldness_cues: cues,
    excerpt: `excerpt-${idx}`,
  });

  it("triggers EmotionalGap for close relationships on 2+ consecutive severe deflections", () => {
    const notes = evaluateHybridGate("close", false, [highDeflect(1), highDeflect(2)]);
    assert.equal(notes.length, 1);
    assert.equal(notes[0].kind, "EmotionalGap");
    assert.equal(notes[0].turn_start, 1);
    assert.equal(notes[0].turn_end, 2);
  });

  it("suppresses EmotionalGap for distant relationships and intentional coldness", () => {
    assert.deepEqual(evaluateHybridGate("distant", false, [highDeflect(1), highDeflect(2)]), []);
    assert.deepEqual(evaluateHybridGate("close", true, [highDeflect(1), highDeflect(2)]), []);
    assert.deepEqual(
      evaluateHybridGate("close", false, [highDeflect(1, true), highDeflect(2, true)]),
      []
    );
  });

  it("triggers DeflectionLoop for 3+ non-covered deflection turns", () => {
    const turns = [
      { ...highDeflect(1), distress_severity: 3 },
      {
        turn_index: 2,
        distress_severity: 2,
        distress_signals: [],
        response_cost: "MediumAck" as const,
        deflection_pattern: null,
        intentional_coldness_cues: false,
        excerpt: "mid",
      },
      { ...highDeflect(3), distress_severity: 3 },
      { ...highDeflect(4), distress_severity: 3 },
    ];
    const notes = evaluateHybridGate("acquaintance", false, turns);
    assert.equal(notes.length, 1);
    assert.equal(notes[0].kind, "DeflectionLoop");
    assert.equal(notes[0].turn_start, 1);
    assert.equal(notes[0].turn_end, 4);
  });
});

describe("worker.fetch", () => {
  const baseEnv: Env = {
    LLM_API_KEY: "test-key",
    LLM_BASE_URL: "https://mock.llm.invalid/v1",
    LLM_MODEL: "mock-model",
    DYNAMIC_HINTS: "false",
    FREE_DAILY_LIMIT: "2",
    MAX_CHARS: "6000",
  };

  it("handles OPTIONS preflight and rejects non-POST methods", async () => {
    const optRes = await worker.fetch(
      new Request("https://worker.invalid/", { method: "OPTIONS" }),
      baseEnv
    );
    assert.equal(optRes.status, 204);
    assert.equal(optRes.headers.get("Access-Control-Allow-Origin"), "*");

    const getRes = await worker.fetch(
      new Request("https://worker.invalid/", { method: "GET" }),
      baseEnv
    );
    assert.equal(getRes.status, 405);
  });

  it("returns 503 without API key and 400 for empty or over-limit text", async () => {
    const noKeyRes = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ text: "hello" }),
      }),
      {}
    );
    assert.equal(noKeyRes.status, 503);

    const emptyRes = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ text: "   " }),
      }),
      baseEnv
    );
    assert.equal(emptyRes.status, 400);

    const longRes = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ text: "あ".repeat(101) }),
      }),
      { ...baseEnv, MAX_CHARS: "100" }
    );
    assert.equal(longRes.status, 400);
  });

  it("fails closed with 403 when TURNSTILE_SECRET_KEY is set without token", async () => {
    const res = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "198.51.100.1" },
        body: JSON.stringify({ text: "「テスト」" }),
      }),
      { ...baseEnv, TURNSTILE_SECRET_KEY: "dummy-secret" }
    );
    assert.equal(res.status, 403);
  });

  it("enforces RATE_LIMIT_KV quota with 429", async () => {
    const store = new Map<string, string>();
    const kv = {
      async get(key: string) {
        return store.get(key) ?? null;
      },
      async put(key: string, value: string) {
        store.set(key, value);
      },
    };
    const today = new Date().toISOString().slice(0, 10);
    store.set(`rl:${today}:203.0.113.7`, "2");

    const res = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "203.0.113.7" },
        body: JSON.stringify({ text: "「テスト」" }),
      }),
      { ...baseEnv, RATE_LIMIT_KV: kv }
    );
    assert.equal(res.status, 429);
  });

  it("returns template sticky notes on mocked LLM response", async () => {
    globalThis.fetch = (async () =>
      new Response(
        JSON.stringify({
          choices: [
            {
              message: {
                content: JSON.stringify({
                  turns: [
                    {
                      turn_index: 1,
                      distress_severity: 4,
                      distress_signals: ["震えていた"],
                      response_cost: "LowCostDeflection",
                      deflection_pattern: "一般論への逃げ",
                      intentional_coldness_cues: false,
                      excerpt: "T1",
                    },
                    {
                      turn_index: 2,
                      distress_severity: 4,
                      distress_signals: ["涙が落ちた"],
                      response_cost: "LowCostDeflection",
                      deflection_pattern: "一般論への逃げ",
                      intentional_coldness_cues: false,
                      excerpt: "T2",
                    },
                  ],
                }),
              },
            },
          ],
        }),
        { status: 200, headers: { "Content-Type": "application/json" } }
      )) as typeof fetch;

    const text = "「もうだめだ」\n「まあ寝れば治るよ」\n「手が震えてるんだ」\n「気にしすぎだって」";
    const res = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "CF-Connecting-IP": "192.0.2.10",
        },
        body: JSON.stringify({ text, relationship: "close", intentional_coldness: false }),
      }),
      baseEnv
    );
    assert.equal(res.status, 200);
    const data = (await res.json()) as {
      turn_count: number;
      hint_source: string;
      privacy: string;
      notes: Array<{ kind: string; turn_start: number; turn_end: number }>;
    };
    assert.equal(data.turn_count, 2);
    assert.equal(data.hint_source, "template");
    assert.equal(data.privacy, "manuscript_discarded_in_memory");
    assert.equal(data.notes.length, 1);
    assert.equal(data.notes[0].kind, "EmotionalGap");
    assert.equal(data.notes[0].turn_start, 1);
    assert.equal(data.notes[0].turn_end, 2);
  });
});

describe("worker.fetch dynamic hints, retry, and BYOK", () => {
  const sampleText =
    "「もうだめだ」\n「まあ寝れば治るよ」\n「手が震えてるんだ」\n「気にしすぎだって」";

  const makeTurnsResponse = (overrides?: Partial<Record<string, unknown>>) =>
    new Response(
      JSON.stringify({
        choices: [
          {
            message: {
              content: JSON.stringify({
                turns: [
                  {
                    turn_index: 1,
                    distress_severity: 4,
                    distress_signals: ["震えていた"],
                    response_cost: "LowCostDeflection",
                    deflection_pattern: "一般論への逃げ",
                    intentional_coldness_cues: false,
                    excerpt: "T1",
                    ...overrides,
                  },
                  {
                    turn_index: 2,
                    distress_severity: 4,
                    distress_signals: ["涙が落ちた"],
                    response_cost: "LowCostDeflection",
                    deflection_pattern: "一般論への逃げ",
                    intentional_coldness_cues: false,
                    excerpt: "T2",
                    ...overrides,
                  },
                ],
              }),
            },
          },
        ],
      }),
      { status: 200, headers: { "Content-Type": "application/json" } }
    );

  const envWithDynamic: Env = {
    LLM_API_KEY: "test-key",
    LLM_BASE_URL: "https://mock.llm.invalid/v1",
    LLM_MODEL: "mock-model",
    DYNAMIC_HINTS: "true",
    FREE_DAILY_LIMIT: "5",
    MAX_CHARS: "6000",
  };

  it("enriches notes when DYNAMIC_HINTS=true and returns hint_source='dynamic'", async () => {
    let callCount = 0;
    globalThis.fetch = (async () => {
      callCount += 1;
      if (callCount === 1) return makeTurnsResponse();
      return new Response(
        JSON.stringify({
          choices: [
            {
              message: {
                content: JSON.stringify({
                  question: "動的問いかけテスト？",
                  direction_hints: ["動的ヒント1", "動的ヒント2"],
                  dialogue_ideas: ["「動的セリフ1」", "「動的セリフ2」"],
                }),
              },
            },
          ],
        }),
        { status: 200, headers: { "Content-Type": "application/json" } }
      );
    }) as typeof fetch;

    const res = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "192.0.2.21" },
        body: JSON.stringify({ text: sampleText, relationship: "close" }),
      }),
      envWithDynamic
    );
    assert.equal(res.status, 200);
    const data = (await res.json()) as {
      hint_source: string;
      notes: Array<{ question: string; direction_hints: string[]; dialogue_ideas: string[] }>;
    };
    assert.equal(data.hint_source, "dynamic");
    assert.equal(data.notes[0].question, "動的問いかけテスト？");
    assert.deepEqual(data.notes[0].direction_hints, ["動的ヒント1", "動的ヒント2"]);
    assert.equal(callCount, 2);
  });

  it("falls back safely to template notes when dynamic hint LLM call fails", async () => {
    let callCount = 0;
    globalThis.fetch = (async () => {
      callCount += 1;
      if (callCount === 1) return makeTurnsResponse();
      return new Response("upstream error", { status: 500 });
    }) as typeof fetch;

    const res = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "192.0.2.22" },
        body: JSON.stringify({ text: sampleText, relationship: "close" }),
      }),
      envWithDynamic
    );
    assert.equal(res.status, 200);
    const data = (await res.json()) as {
      hint_source: string;
      notes: Array<{ kind: string }>;
    };
    assert.equal(data.hint_source, "template");
    assert.equal(data.notes.length, 1);
    assert.equal(data.notes[0].kind, "EmotionalGap");
  });

  it("retries extraction once on invalid JSON and returns 502 if both attempts fail", async () => {
    let callCount = 0;
    globalThis.fetch = (async () => {
      callCount += 1;
      if (callCount === 1) {
        return new Response(
          JSON.stringify({ choices: [{ message: { content: "not json" } }] }),
          { status: 200, headers: { "Content-Type": "application/json" } }
        );
      }
      return makeTurnsResponse();
    }) as typeof fetch;

    const okRes = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "192.0.2.23" },
        body: JSON.stringify({ text: sampleText, relationship: "close" }),
      }),
      { ...envWithDynamic, DYNAMIC_HINTS: "false" }
    );
    assert.equal(okRes.status, 200);
    assert.equal(callCount, 2);

    globalThis.fetch = (async () =>
      new Response(
        JSON.stringify({ choices: [{ message: { content: "still not json" } }] }),
        { status: 200, headers: { "Content-Type": "application/json" } }
      )) as typeof fetch;

    const failRes = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "192.0.2.24" },
        body: JSON.stringify({ text: sampleText, relationship: "close" }),
      }),
      { ...envWithDynamic, DYNAMIC_HINTS: "false" }
    );
    assert.equal(failRes.status, 502);
  });

  it("allows BYOK requests to bypass Turnstile and KV daily limit", async () => {
    let usedAuth = "";
    globalThis.fetch = (async (_url: string | URL | Request, init?: RequestInit) => {
      const headers = (init?.headers ?? {}) as Record<string, string>;
      usedAuth = headers.Authorization || "";
      return makeTurnsResponse();
    }) as typeof fetch;

    const today = new Date().toISOString().slice(0, 10);
    const kv = {
      async get(key: string) {
        return key === `rl:${today}:203.0.113.99` ? "99" : null;
      },
      async put() {
        throw new Error("BYOK must not write KV quota");
      },
    };

    const res = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "CF-Connecting-IP": "203.0.113.99",
          "X-User-Api-Key": "byok-secret-key",
        },
        body: JSON.stringify({ text: sampleText, relationship: "close" }),
      }),
      {
        ...envWithDynamic,
        DYNAMIC_HINTS: "false",
        TURNSTILE_SECRET_KEY: "dummy-secret",
        RATE_LIMIT_KV: kv,
      }
    );
    assert.equal(res.status, 200);
    assert.equal(usedAuth, "Bearer byok-secret-key");
  });
});

describe("evaluateHybridGate capping", () => {
  it("sorts by priority and caps output to at most 3 notes", () => {
    const gap = (idx: number, severity: number) => ({
      turn_index: idx,
      distress_severity: severity,
      distress_signals: [`sig-${idx}`],
      response_cost: "LowCostDeflection" as const,
      deflection_pattern: "一般論への逃げ",
      intentional_coldness_cues: false,
      excerpt: `e-${idx}`,
    });
    const ack = (idx: number) => ({
      turn_index: idx,
      distress_severity: 1,
      distress_signals: [],
      response_cost: "MediumAck" as const,
      deflection_pattern: null,
      intentional_coldness_cues: false,
      excerpt: `ack-${idx}`,
    });
    const turns = [
      gap(1, 4), gap(2, 4), ack(3),
      gap(4, 5), gap(5, 5), ack(6),
      gap(7, 4), gap(8, 4), ack(9),
      gap(10, 4), gap(11, 4),
    ];
    const notes = evaluateHybridGate("close", false, turns);
    assert.equal(notes.length, 3);
    assert.equal(notes[0].turn_start, 4);
    assert.equal(notes[0].turn_end, 5);
  });
});

describe("worker.fetch mixed hint_source and Turnstile pass", () => {
  it("returns hint_source='mixed' when one dynamic hint succeeds and another fails", async () => {
    let callCount = 0;
    globalThis.fetch = (async () => {
      callCount += 1;
      if (callCount === 1) {
        return new Response(
          JSON.stringify({
            choices: [
              {
                message: {
                  content: JSON.stringify({
                    turns: [
                      {
                        turn_index: 1,
                        distress_severity: 4,
                        distress_signals: ["震え"],
                        response_cost: "LowCostDeflection",
                        deflection_pattern: "一般論への逃げ",
                        intentional_coldness_cues: false,
                        excerpt: "T1",
                      },
                      {
                        turn_index: 2,
                        distress_severity: 4,
                        distress_signals: ["涙"],
                        response_cost: "LowCostDeflection",
                        deflection_pattern: "一般論への逃げ",
                        intentional_coldness_cues: false,
                        excerpt: "T2",
                      },
                      {
                        turn_index: 3,
                        distress_severity: 1,
                        distress_signals: [],
                        response_cost: "MediumAck",
                        deflection_pattern: null,
                        intentional_coldness_cues: false,
                        excerpt: "T3",
                      },
                      {
                        turn_index: 4,
                        distress_severity: 4,
                        distress_signals: ["息苦しい"],
                        response_cost: "LowCostDeflection",
                        deflection_pattern: "一般論への逃げ",
                        intentional_coldness_cues: false,
                        excerpt: "T4",
                      },
                      {
                        turn_index: 5,
                        distress_severity: 4,
                        distress_signals: ["眠れない"],
                        response_cost: "LowCostDeflection",
                        deflection_pattern: "一般論への逃げ",
                        intentional_coldness_cues: false,
                        excerpt: "T5",
                      },
                    ],
                  }),
                },
              },
            ],
          }),
          { status: 200, headers: { "Content-Type": "application/json" } }
        );
      }
      if (callCount === 2) {
        return new Response(
          JSON.stringify({
            choices: [
              {
                message: {
                  content: JSON.stringify({
                    question: "動的ヒント成功？",
                    direction_hints: ["演出A"],
                    dialogue_ideas: ["「セリフA」"],
                  }),
                },
              },
            ],
          }),
          { status: 200, headers: { "Content-Type": "application/json" } }
        );
      }
      return new Response("error", { status: 502 });
    }) as typeof fetch;

    const text = [
      "「もうだめだ」", "「大丈夫」",
      "「震える」", "「気にしすぎ」",
      "「少し休もう」", "「うん」",
      "「息が苦しい」", "「寝れば治る」",
      "「眠れない」", "「明日考えよう」",
    ].join("\n");

    const res = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: { "Content-Type": "application/json", "CF-Connecting-IP": "192.0.2.30" },
        body: JSON.stringify({ text, relationship: "close" }),
      }),
      {
        LLM_API_KEY: "test-key",
        LLM_BASE_URL: "https://mock.llm.invalid/v1",
        LLM_MODEL: "mock-model",
        DYNAMIC_HINTS: "true",
        FREE_DAILY_LIMIT: "5",
      }
    );
    assert.equal(res.status, 200);
    const data = (await res.json()) as { hint_source: string; notes: Array<{ question: string }> };
    assert.equal(data.hint_source, "mixed");
    assert.equal(data.notes.length, 3);
    assert.equal(data.notes.some((n) => n.question === "動的ヒント成功？"), true);
  });

  it("allows requests when Turnstile siteverify returns success=true", async () => {
    const calledUrls: string[] = [];
    globalThis.fetch = (async (input: string | URL | Request) => {
      const url = typeof input === "string" ? input : input instanceof URL ? input.href : input.url;
      calledUrls.push(url);
      if (url.includes("challenges.cloudflare.com/turnstile")) {
        return new Response(JSON.stringify({ success: true }), {
          status: 200,
          headers: { "Content-Type": "application/json" },
        });
      }
      return new Response(
        JSON.stringify({
          choices: [
            {
              message: {
                content: JSON.stringify({
                  turns: [
                    {
                      turn_index: 1,
                      distress_severity: 1,
                      distress_signals: [],
                      response_cost: "MediumAck",
                      deflection_pattern: null,
                      intentional_coldness_cues: false,
                      excerpt: "T1",
                    },
                  ],
                }),
              },
            },
          ],
        }),
        { status: 200, headers: { "Content-Type": "application/json" } }
      );
    }) as typeof fetch;

    const res = await worker.fetch(
      new Request("https://worker.invalid/", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          "CF-Connecting-IP": "192.0.2.31",
          "CF-Turnstile-Response": "valid-token",
        },
        body: JSON.stringify({ text: "「今日はいい天気だね」", relationship: "close" }),
      }),
      {
        LLM_API_KEY: "test-key",
        LLM_BASE_URL: "https://mock.llm.invalid/v1",
        LLM_MODEL: "mock-model",
        TURNSTILE_SECRET_KEY: "dummy-secret",
        DYNAMIC_HINTS: "false",
        FREE_DAILY_LIMIT: "5",
      }
    );
    assert.equal(res.status, 200);
    assert.equal(calledUrls.some((u) => u.includes("turnstile/v0/siteverify")), true);
  });
});
