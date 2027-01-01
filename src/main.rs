use fusen_editor::fixtures::{TestCase, all_cases};
use fusen_editor::gate::{GateConfig, evaluate_episode};
use fusen_editor::json_parser::{parse_and_validate_turns, parse_json_from_llm};
use fusen_editor::prompts::build_blind_extractor_prompt;
use fusen_editor::splitter::split_into_turns;
use std::io::Read;

fn run_offline() {
    let cfg = GateConfig::default();
    let cases = all_cases();
    let mut tp = 0usize;
    let mut tn = 0usize;
    let mut fp = 0usize;
    let mut fn_count = 0usize;

    println!("=== Novel Harness Hybrid Gate Offline PoC ===");
    for c in &cases {
        let blocks = split_into_turns(c.sample_episode_text);
        assert_eq!(blocks.len(), c.turns.len(), "Splitter mismatch on {}", c.id);
        let alerts = evaluate_episode(
            c.relationship,
            c.author_declared_intentional_coldness,
            &c.turns,
            &cfg,
        );
        let triggered = !alerts.is_empty();
        match (c.expected_alert, triggered) {
            (true, true) => tp += 1,
            (false, false) => tn += 1,
            (false, true) => fp += 1,
            (true, false) => fn_count += 1,
        }
        println!(
            "[{}] {} (turns={}) -> expected={}, triggered={}, alerts={}",
            if triggered == c.expected_alert {
                "PASS"
            } else {
                "FAIL"
            },
            c.id,
            blocks.len(),
            c.expected_alert,
            triggered,
            alerts.len()
        );
    }
    println!(
        "Summary: total={} | TP={} TN={} FP={} FN={}",
        cases.len(),
        tp,
        tn,
        fp,
        fn_count
    );
    assert_eq!(fp, 0);
    assert_eq!(fn_count, 0);
}

fn find_case(id: &str) -> TestCase {
    all_cases()
        .into_iter()
        .find(|c| c.id == id || c.id.starts_with(id))
        .unwrap_or_else(|| panic!("Unknown case id: {id}"))
}

fn run_eval_batch_stdin() {
    let mut buf = String::new();
    std::io::stdin()
        .read_to_string(&mut buf)
        .expect("Failed to read stdin");
    let root = parse_json_from_llm(&buf).expect("Failed to parse LLM JSON");
    let cases_arr = root
        .get("cases")
        .and_then(|v| v.as_arr())
        .expect("Missing 'cases' array in batch JSON");

    let cfg = GateConfig::default();
    let mut tp = 0usize;
    let mut tn = 0usize;
    let mut fp = 0usize;
    let mut fn_count = 0usize;
    let mut validation_errors = 0usize;

    for item in cases_arr {
        let id = item
            .get("id")
            .and_then(|v| v.as_str())
            .expect("Missing case id");
        let c = find_case(id);
        let expected_turns = split_into_turns(c.sample_episode_text).len();
        match parse_and_validate_turns(item, expected_turns) {
            Ok(turns) => {
                let alerts = evaluate_episode(
                    c.relationship,
                    c.author_declared_intentional_coldness,
                    &turns,
                    &cfg,
                );
                let triggered = !alerts.is_empty();
                let pass = triggered == c.expected_alert;
                match (c.expected_alert, triggered) {
                    (true, true) => tp += 1,
                    (false, false) => tn += 1,
                    (false, true) => fp += 1,
                    (true, false) => fn_count += 1,
                }
                let sev_summary: Vec<String> = turns
                    .iter()
                    .map(|t| {
                        format!(
                            "T{}:sev={},cost={:?},cold={}",
                            t.turn_index,
                            t.distress_severity,
                            t.response_cost,
                            t.intentional_coldness_cues
                        )
                    })
                    .collect();
                println!(
                    "[{}] {} (1:1 turns={}/{}) -> expected={}, triggered={}, alerts={} | {}",
                    if pass { "PASS" } else { "FAIL" },
                    c.id,
                    turns.len(),
                    expected_turns,
                    c.expected_alert,
                    triggered,
                    alerts.len(),
                    sev_summary.join(" ; ")
                );
                for (i, a) in alerts.iter().enumerate() {
                    println!(
                        "  付箋#{}: {:?} (T{}..T{}) -> {}",
                        i + 1,
                        a.kind,
                        a.turn_start,
                        a.turn_end,
                        a.question
                    );
                }
            }
            Err(e) => {
                validation_errors += 1;
                println!("[SCHEMA_ERR] {} -> {}", c.id, e);
            }
        }
    }

    println!(
        "Batch Summary: evaluated={} | TP={} TN={} FP={} FN={} | schema_errors={}",
        cases_arr.len(),
        tp,
        tn,
        fp,
        fn_count,
        validation_errors
    );
}

fn build_long_smoke_manuscript(target_min_chars: usize) -> String {
    let scene = "「……最近ずっと眠れなくて、このまま消えたいって思うことがある」Bの声は掠れ、マグカップを持つ手が震えていた。\n\
雨粒が窓ガラスをゆっくりと伝い落ち、部屋には時計の秒針だけが規則正しく響いている。\n\
「なるほど。まあ、人それぞれペースがあるからね。無理しないのが一番だよ」Aは表情を変えずにノートへ視線を落とした。\n\
「いや、本当に壊れそうなんだ。誰にも言えなくて、お前にだけは聞いてほしくて――」Bの目から涙がこぼれた。\n\
「そうか。でも結局は個人の問題だからね。ところで明日の集合時間、九時でよかったかな」Aは淡々とスマホを確認した。\n";
    let mut out = String::new();
    while out.chars().count() < target_min_chars {
        out.push_str(scene);
        out.push('\n');
    }
    out
}

fn run_bench_long() {
    let manuscript = build_long_smoke_manuscript(3800);
    let char_count = manuscript.chars().count();
    let start = std::time::Instant::now();
    let blocks = split_into_turns(&manuscript);
    let prompt = build_blind_extractor_prompt(&blocks);
    let elapsed_us = start.elapsed().as_micros();

    let contiguous = blocks
        .iter()
        .enumerate()
        .all(|(i, b)| b.turn_index == i + 1);
    println!(
        "bench-long: chars={} | turns={} | prompt_chars={} | contiguous={} | elapsed_us={}",
        char_count,
        blocks.len(),
        prompt.chars().count(),
        contiguous,
        elapsed_us
    );
    assert!(
        char_count >= 3000 && char_count <= 6000,
        "unexpected char count: {char_count}"
    );
    assert!(contiguous, "turn indices must be contiguous 1..=N");
    assert!(!blocks.is_empty(), "must produce non-empty turn blocks");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("prompt") => {
            let id = args.get(2).expect("Usage: prompt <case_id>");
            let c = find_case(id);
            let blocks = split_into_turns(c.sample_episode_text);
            println!("{}", build_blind_extractor_prompt(&blocks));
        }
        Some("eval-batch") => run_eval_batch_stdin(),
        Some("bench-long") => run_bench_long(),
        _ => run_offline(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fusen_editor::prompts::build_editor_hint_prompt;

    #[test]
    fn splitter_matches_all_fixture_turn_counts() {
        for c in all_cases() {
            let blocks = split_into_turns(c.sample_episode_text);
            assert_eq!(
                blocks.len(),
                c.turns.len(),
                "Turn count mismatch on {}",
                c.id
            );
        }
    }

    #[test]
    fn splitter_groups_dialogue_with_interleaved_narration() {
        let text = "「……もう限界なんだ」\n\nBは震える手でカップを置いた。\n目が赤く充血している。\n「なるほど。無理しないでね」\nAは視線も上げずにスマホを操作した。\n\n「本気で壊れそうなんだ」\n「まあ、個人の問題だからね」\nAはそのまま立ち上がった。";
        let blocks = split_into_turns(text);
        assert_eq!(blocks.len(), 2);
        assert!(blocks[0].text.contains("Bは震える手でカップを置いた。"));
        assert!(
            blocks[0]
                .text
                .contains("Aは視線も上げずにスマホを操作した。")
        );
        assert!(blocks[1].text.contains("「本気で壊れそうなんだ」"));
        assert!(blocks[1].text.contains("Aはそのまま立ち上がった。"));
    }

    #[test]
    fn splitter_chunks_long_narration_without_dialogue() {
        let para =
            "雨の降る夜だった。窓の外では街灯が滲んで揺れ、時計の秒針だけが規則正しく響いていた。";
        let long_text = std::iter::repeat_n(para, 18).collect::<Vec<_>>().join("\n");
        let blocks = split_into_turns(&long_text);
        assert!(blocks.len() >= 2);
        assert!(
            blocks
                .iter()
                .enumerate()
                .all(|(i, b)| b.turn_index == i + 1)
        );
    }

    #[test]
    fn blind_prompt_requires_verbatim_distress_signals() {
        let blocks = split_into_turns("「消えたい」\n「そうか」");
        let p = build_blind_extractor_prompt(&blocks);
        assert!(p.contains("分析用語ではなく、本文中のセリフや描写をそのまま短く引用"));
    }

    #[test]
    fn json_parser_enforces_1_to_1_turn_cardinality() {
        let collapsed = r#"{"turns":[{"turn_index":1,"distress_severity":5,"response_cost":"LowCostDeflection","intentional_coldness_cues":false}]}"#;
        let val = parse_json_from_llm(collapsed).unwrap();
        let err = parse_and_validate_turns(&val, 2).unwrap_err();
        assert!(err.contains("Turn cardinality mismatch"));
    }

    #[test]
    fn json_parser_accepts_fenced_valid_output() {
        let raw = "```json\n{\"turns\":[{\"turn_index\":1,\"distress_severity\":5,\"distress_signals\":[\"消えたい\"],\"response_cost\":\"LowCostDeflection\",\"deflection_pattern\":\"一般論\",\"intentional_coldness_cues\":false,\"excerpt\":\"...\"},{\"turn_index\":2,\"distress_severity\":5,\"distress_signals\":[\"涙\"],\"response_cost\":\"LowCostDeflection\",\"deflection_pattern\":\"話題逸らし\",\"intentional_coldness_cues\":false,\"excerpt\":\"...\"}]}\n```";
        let val = parse_json_from_llm(raw).unwrap();
        let turns = parse_and_validate_turns(&val, 2).unwrap();
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].distress_severity, 5);
    }

    #[test]
    fn json_parser_rejects_fractional_severity_or_turn_index() {
        let fractional_severity = r#"{"turns":[{"turn_index":1,"distress_severity":4.9,"distress_signals":[],"response_cost":"LowCostDeflection","intentional_coldness_cues":false,"excerpt":"x"}]}"#;
        let val = parse_json_from_llm(fractional_severity).unwrap();
        let err = parse_and_validate_turns(&val, 1).unwrap_err();
        assert!(err.contains("Missing distress_severity"), "{err}");

        let fractional_turn = r#"{"turns":[{"turn_index":1.9,"distress_severity":4,"distress_signals":[],"response_cost":"LowCostDeflection","intentional_coldness_cues":false,"excerpt":"x"}]}"#;
        let val = parse_json_from_llm(fractional_turn).unwrap();
        let err = parse_and_validate_turns(&val, 1).unwrap_err();
        assert!(err.contains("Missing turn_index"), "{err}");
    }

    #[test]
    fn hybrid_gate_achieves_zero_fp_and_zero_fn_on_benchmark() {
        let cfg = GateConfig::default();
        for c in all_cases() {
            let alerts = evaluate_episode(
                c.relationship,
                c.author_declared_intentional_coldness,
                &c.turns,
                &cfg,
            );
            assert_eq!(!alerts.is_empty(), c.expected_alert, "Mismatch on {}", c.id);
        }
    }

    #[test]
    fn editor_hint_prompt_forbids_full_rewrite_and_raw_scores() {
        let p = build_editor_hint_prompt("AとBは親友", "抜粋", "温度差検知");
        assert!(p.contains("段落リライト）は絶対にしない"));
        assert!(p.contains("内部スコアや専門用語は書かない"));
    }
}

#[cfg(test)]
mod dynamic_hint_tests {
    use fusen_editor::json_parser::{parse_and_validate_hint, parse_json_from_llm};
    use fusen_editor::prompts::build_editor_hint_prompt;

    #[test]
    fn editor_hint_prompt_requests_json_and_tone_match() {
        let p = build_editor_hint_prompt("AとBは親友", "「私は大丈夫です」", "温度差検知");
        assert!(p.contains("【出力形式（JSONのみ）】"));
        assert!(p.contains("口調・一人称・語尾に合わせること"));
    }

    #[test]
    fn hint_parser_accepts_fenced_valid_hint_and_caps_at_two() {
        let raw = "```json\n{\"question\":\"意図的な距離でしょうか？\",\"direction_hints\":[\"手を止める\",\"視線を戻す\",\"3つ目は切り捨て\"],\"dialogue_ideas\":[\"「……ごめん、やっぱり無理だ」\"]}\n```";
        let val = parse_json_from_llm(raw).unwrap();
        let hint = parse_and_validate_hint(&val).unwrap();
        assert_eq!(hint.question, "意図的な距離でしょうか？");
        assert_eq!(hint.direction_hints.len(), 2);
        assert_eq!(hint.dialogue_ideas.len(), 1);
    }

    #[test]
    fn hint_parser_rejects_missing_dialogue_ideas() {
        let raw = r#"{"question":"意図でしょうか？","direction_hints":["間を入れる"],"dialogue_ideas":[]}"#;
        let val = parse_json_from_llm(raw).unwrap();
        let err = parse_and_validate_hint(&val).unwrap_err();
        assert!(err.contains("dialogue_ideas"));
    }
}

#[cfg(test)]
mod bench_tests {
    use super::*;

    #[test]
    fn bench_long_stays_within_limits_and_is_contiguous() {
        let manuscript = build_long_smoke_manuscript(3500);
        let chars = manuscript.chars().count();
        assert!((3500..=6000).contains(&chars), "chars={chars}");
        let blocks = split_into_turns(&manuscript);
        assert!(blocks.len() >= 10);
        assert!(
            blocks
                .iter()
                .enumerate()
                .all(|(i, b)| b.turn_index == i + 1)
        );
    }
}
