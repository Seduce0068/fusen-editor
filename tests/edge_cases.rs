use fusen_editor::json_parser::{
    parse_and_validate_hint, parse_and_validate_turns, parse_json_from_llm,
};
use fusen_editor::splitter::{format_numbered_turns, split_into_turns};

#[test]
fn splitter_handles_empty_and_whitespace_only() {
    assert!(split_into_turns("").is_empty());
    assert!(split_into_turns("   \n\t\r\n　　\n").is_empty());
}

#[test]
fn splitter_handles_crlf_blank_lines_and_fullwidth_spaces() {
    let input = "\r\n　「もう限界だ」　\r\n\r\n\r\n  Bは震えた。 \r\n\r\n「大丈夫だよ」\r\n\r\nAは笑った。\r\n";
    let blocks = split_into_turns(input);
    assert_eq!(blocks.len(), 1);
    assert_eq!(blocks[0].turn_index, 1);
    assert!(blocks[0].text.contains("「もう限界だ」"));
    assert!(blocks[0].text.contains("Bは震えた。"));
    assert!(blocks[0].text.contains("「大丈夫だよ」"));
    assert!(blocks[0].text.contains("Aは笑った。"));
}

#[test]
fn splitter_handles_nested_brackets_and_inner_monologue() {
    let input =
        "「『もういい』って意味じゃないだろ」\n（うるさいな……）\n「黙ってろ」\n「分かったよ」";
    let blocks = split_into_turns(input);
    // 4 dialogue/monologue lines -> 2 turns of 2 utterances each
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].turn_index, 1);
    assert_eq!(blocks[1].turn_index, 2);
    assert!(blocks[0].text.contains("『もういい』"));
    assert!(blocks[0].text.contains("（うるさいな……）"));
    assert!(blocks[1].text.contains("「黙ってろ」"));
    assert!(blocks[1].text.contains("「分かったよ」"));
}

#[test]
fn splitter_merges_trailing_narration_into_last_turn() {
    let input = "「行くぞ」\n「ああ」\n二人は夜の路地へ消えた。\n足音だけが遠ざかっていく。";
    let blocks = split_into_turns(input);
    assert_eq!(blocks.len(), 1);
    assert!(blocks[0].text.contains("足音だけが遠ざかっていく。"));
}

#[test]
fn splitter_chunks_single_dialogue_long_narration_at_boundary() {
    let para = "あ".repeat(250);
    let input = format!("{para}\n{para}\n{para}\n「最後に一言だけ」\n{para}");
    let blocks = split_into_turns(&input);
    assert!(
        blocks.len() >= 2,
        "expected chunking at 600-char boundary, got {}",
        blocks.len()
    );
    assert!(
        blocks
            .iter()
            .enumerate()
            .all(|(i, b)| b.turn_index == i + 1)
    );
}

#[test]
fn format_numbered_turns_outputs_expected_markers() {
    let blocks = split_into_turns("「一」\n「二」\n「三」\n「四」");
    let formatted = format_numbered_turns(&blocks);
    assert!(formatted.starts_with("[T1]\n"));
    assert!(formatted.contains("\n\n[T2]\n"));
}

#[test]
fn json_parser_rejects_malformed_and_non_object_inputs() {
    assert!(parse_json_from_llm("").is_err());
    assert!(parse_json_from_llm("plain prose without braces").is_err());
    assert!(parse_json_from_llm("} reversed {").is_err());
    assert!(parse_json_from_llm("{ \"turns\": [ }").is_err());
    assert!(parse_json_from_llm("{\"turns\": [{\"turn_index\": 1").is_err());
}

#[test]
fn turn_validator_rejects_missing_or_wrong_cardinality() {
    let empty_obj = parse_json_from_llm("{}").unwrap();
    assert!(parse_and_validate_turns(&empty_obj, 1).is_err());

    let wrong_type = parse_json_from_llm(r#"{"turns": "oops"}"#).unwrap();
    assert!(parse_and_validate_turns(&wrong_type, 1).is_err());

    let empty_arr = parse_json_from_llm(r#"{"turns": []}"#).unwrap();
    assert!(parse_and_validate_turns(&empty_arr, 1).is_err());
}

#[test]
fn hint_validator_rejects_malformed_payloads() {
    let empty_obj = parse_json_from_llm("{}").unwrap();
    assert!(parse_and_validate_hint(&empty_obj).is_err());

    let missing_direction =
        parse_json_from_llm(r#"{"question": "意図的ですか？", "dialogue_ideas": ["「ごめん」"]}"#)
            .unwrap();
    assert!(parse_and_validate_hint(&missing_direction).is_err());

    let empty_arrays = parse_json_from_llm(
        r#"{"question": "意図的ですか？", "direction_hints": [], "dialogue_ideas": []}"#,
    )
    .unwrap();
    assert!(parse_and_validate_hint(&empty_arrays).is_err());
}

use fusen_editor::gate::{
    AlertKind, GateConfig, Relationship, ResponseCost, TurnExtraction, evaluate_episode,
};

fn make_turn(
    turn_index: usize,
    distress_severity: u8,
    response_cost: ResponseCost,
    deflection_pattern: Option<&str>,
    intentional_coldness_cues: bool,
) -> TurnExtraction {
    TurnExtraction {
        turn_index,
        distress_severity,
        distress_signals: vec!["震え".to_string()],
        response_cost,
        deflection_pattern: deflection_pattern.map(|s| s.to_string()),
        intentional_coldness_cues,
        excerpt: format!("T{turn_index}"),
    }
}

#[test]
fn gate_suppresses_when_author_declared_intentional_coldness() {
    let turns = vec![
        make_turn(
            1,
            5,
            ResponseCost::LowCostDeflection,
            Some("一般論への逃げ"),
            false,
        ),
        make_turn(
            2,
            5,
            ResponseCost::LowCostDeflection,
            Some("一般論への逃げ"),
            false,
        ),
    ];
    let notes = evaluate_episode(Relationship::Close, true, &turns, &GateConfig::default());
    assert!(notes.is_empty());
}

#[test]
fn gate_suppresses_emotional_gap_for_distant_relationship() {
    let turns = vec![
        make_turn(1, 5, ResponseCost::LowCostDeflection, None, false),
        make_turn(2, 5, ResponseCost::LowCostDeflection, None, false),
    ];
    let notes = evaluate_episode(Relationship::Distant, false, &turns, &GateConfig::default());
    assert!(notes.iter().all(|n| n.kind != AlertKind::EmotionalGap));
}

#[test]
fn gate_triggers_deflection_loop_on_three_non_covered_turns() {
    let turns = vec![
        make_turn(
            1,
            3,
            ResponseCost::LowCostDeflection,
            Some("一般論への逃げ"),
            false,
        ),
        make_turn(
            2,
            3,
            ResponseCost::LowCostDeflection,
            Some("一般論への逃げ"),
            false,
        ),
        make_turn(
            3,
            3,
            ResponseCost::LowCostDeflection,
            Some("一般論への逃げ"),
            false,
        ),
    ];
    let notes = evaluate_episode(
        Relationship::Acquaintance,
        false,
        &turns,
        &GateConfig::default(),
    );
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].kind, AlertKind::DeflectionLoop);
    assert_eq!((notes[0].turn_start, notes[0].turn_end), (1, 3));
}

#[test]
fn gate_caps_output_at_max_alerts_per_episode() {
    let turns = vec![
        make_turn(1, 5, ResponseCost::LowCostDeflection, Some("型A"), false),
        make_turn(2, 5, ResponseCost::LowCostDeflection, Some("型A"), false),
        make_turn(3, 1, ResponseCost::MediumAck, None, false),
        make_turn(4, 5, ResponseCost::LowCostDeflection, Some("型A"), false),
        make_turn(5, 5, ResponseCost::LowCostDeflection, Some("型A"), false),
        make_turn(6, 1, ResponseCost::MediumAck, None, false),
        make_turn(7, 5, ResponseCost::LowCostDeflection, Some("型A"), false),
        make_turn(8, 5, ResponseCost::LowCostDeflection, Some("型A"), false),
        make_turn(9, 1, ResponseCost::MediumAck, None, false),
        make_turn(10, 5, ResponseCost::LowCostDeflection, Some("型A"), false),
        make_turn(11, 5, ResponseCost::LowCostDeflection, Some("型A"), false),
    ];
    let cfg = GateConfig::default();
    let notes = evaluate_episode(Relationship::Close, false, &turns, &cfg);
    assert_eq!(notes.len(), cfg.max_alerts_per_episode);
}

#[test]
fn turn_validator_rejects_out_of_range_severity_and_invalid_cost() {
    let sev_zero = parse_json_from_llm(
        r#"{"turns":[{"turn_index":1,"distress_severity":0,"response_cost":"LowCostDeflection","intentional_coldness_cues":false}]}"#,
    )
    .unwrap();
    assert!(parse_and_validate_turns(&sev_zero, 1).is_err());

    let sev_six = parse_json_from_llm(
        r#"{"turns":[{"turn_index":1,"distress_severity":6,"response_cost":"LowCostDeflection","intentional_coldness_cues":false}]}"#,
    )
    .unwrap();
    assert!(parse_and_validate_turns(&sev_six, 1).is_err());

    let bad_cost = parse_json_from_llm(
        r#"{"turns":[{"turn_index":1,"distress_severity":3,"response_cost":"UnknownCost","intentional_coldness_cues":false}]}"#,
    )
    .unwrap();
    assert!(parse_and_validate_turns(&bad_cost, 1).is_err());

    let wrong_order = parse_json_from_llm(
        r#"{"turns":[{"turn_index":2,"distress_severity":3,"response_cost":"MediumAck","intentional_coldness_cues":false}]}"#,
    )
    .unwrap();
    assert!(parse_and_validate_turns(&wrong_order, 1).is_err());
}

#[test]
fn turn_validator_filters_sentinel_deflection_patterns_and_decodes_unicode() {
    let obj = parse_json_from_llm(
        r#"{"turns":[
            {"turn":1,"distress_severity":4,"distress_signals":["\u300c\u52a9\u3051\u3066\u300d"],"response_cost":"LowCostDeflection","deflection_pattern":"null","intentional_coldness_cues":false},
            {"turn":2,"distress_severity":4,"distress_signals":[],"response_cost":"LowCostDeflection","deflection_pattern":"none","intentional_coldness_cues":false}
        ]}"#,
    )
    .unwrap();
    let turns = parse_and_validate_turns(&obj, 2).unwrap();
    assert_eq!(turns[0].distress_signals, vec!["「助けて」".to_string()]);
    assert_eq!(turns[0].deflection_pattern, None);
    assert_eq!(turns[1].deflection_pattern, None);
}

#[test]
fn gate_suppresses_deflection_loop_when_covered_by_emotional_gap() {
    let turns = vec![
        TurnExtraction {
            turn_index: 1,
            distress_severity: 4,
            distress_signals: vec!["限界だ".to_string()],
            response_cost: ResponseCost::LowCostDeflection,
            deflection_pattern: Some("一般論".to_string()),
            intentional_coldness_cues: false,
            excerpt: "t1".to_string(),
        },
        TurnExtraction {
            turn_index: 2,
            distress_severity: 4,
            distress_signals: vec!["壊れそう".to_string()],
            response_cost: ResponseCost::LowCostDeflection,
            deflection_pattern: Some("一般論".to_string()),
            intentional_coldness_cues: false,
            excerpt: "t2".to_string(),
        },
        TurnExtraction {
            turn_index: 3,
            distress_severity: 5,
            distress_signals: vec!["助けて".to_string()],
            response_cost: ResponseCost::LowCostDeflection,
            deflection_pattern: Some("一般論".to_string()),
            intentional_coldness_cues: false,
            excerpt: "t3".to_string(),
        },
    ];
    let alerts = evaluate_episode(Relationship::Close, false, &turns, &GateConfig::default());
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts[0].kind, AlertKind::EmotionalGap);
    assert_eq!(alerts[0].turn_start, 1);
    assert_eq!(alerts[0].turn_end, 3);
}

#[test]
fn gate_uses_fallback_signal_text_when_distress_signals_empty() {
    let turns = vec![
        TurnExtraction {
            turn_index: 1,
            distress_severity: 4,
            distress_signals: vec![],
            response_cost: ResponseCost::LowCostDeflection,
            deflection_pattern: None,
            intentional_coldness_cues: false,
            excerpt: "t1".to_string(),
        },
        TurnExtraction {
            turn_index: 2,
            distress_severity: 4,
            distress_signals: vec![],
            response_cost: ResponseCost::LowCostDeflection,
            deflection_pattern: None,
            intentional_coldness_cues: false,
            excerpt: "t2".to_string(),
        },
    ];
    let alerts = evaluate_episode(Relationship::Close, false, &turns, &GateConfig::default());
    assert_eq!(alerts.len(), 1);
    assert!(alerts[0].question.contains("深刻な限界サイン"));
}

#[test]
fn splitter_chunks_leading_narration_before_dialogues() {
    let para1 = "あ".repeat(350);
    let para2 = "い".repeat(350);
    let episode = format!("{para1}\n{para2}\n「大丈夫か？」\n「うん、平気」");
    let blocks = split_into_turns(&episode);
    assert_eq!(blocks.len(), 2);
    assert_eq!(blocks[0].turn_index, 1);
    assert_eq!(blocks[0].text, para1);
    assert_eq!(blocks[1].turn_index, 2);
    assert!(blocks[1].text.starts_with(&para2));
    assert!(blocks[1].text.contains("「大丈夫か？」"));
    assert!(blocks[1].text.contains("「うん、平気」"));
}

#[test]
fn splitter_keeps_exact_600_chars_in_single_turn_and_splits_at_601() {
    let exact_600 = format!("{}\n{}", "あ".repeat(300), "い".repeat(300));
    assert_eq!(split_into_turns(&exact_600).len(), 1);

    let over_601 = format!("{}\n{}", "あ".repeat(300), "い".repeat(301));
    assert_eq!(split_into_turns(&over_601).len(), 2);
}

#[test]
fn blind_extractor_prompt_includes_turn_bounds_and_blind_rules() {
    let blocks = vec![
        fusen_editor::splitter::TurnBlock {
            turn_index: 1,
            text: "「もう無理だ」".to_string(),
        },
        fusen_editor::splitter::TurnBlock {
            turn_index: 2,
            text: "「大丈夫だよ」".to_string(),
        },
        fusen_editor::splitter::TurnBlock {
            turn_index: 3,
            text: "「本当に？」".to_string(),
        },
    ];
    let prompt = fusen_editor::prompts::build_blind_extractor_prompt(&blocks);
    assert!(prompt.contains("[T1] から [T3] の 3 ブロックに分割済み"));
    assert!(prompt.contains("turn_index: 1..=3"));
    assert!(prompt.contains("全3ターン"));
    assert!(prompt.contains("[T1]\n「もう無理だ」"));
    assert!(prompt.contains("[T3]\n「本当に？」"));
    assert!(prompt.contains("intentional_coldness_cues"));
    assert!(prompt.contains("性格の正当化は禁止"));
}

#[test]
fn editor_hint_prompt_embeds_context_and_non_rewrite_rules() {
    let prompt = fusen_editor::prompts::build_editor_hint_prompt(
        "長年の親友",
        "「眠れない」\n「そうか」",
        "強い限界サインの直後に低コスト受け流しが続いています",
    );
    assert!(prompt.contains("【関係性メモ】\n長年の親友"));
    assert!(
        prompt.contains("【検知された状況】\n強い限界サインの直後に低コスト受け流しが続いています")
    );
    assert!(prompt.contains("【該当箇所抜粋】\n「眠れない」\n「そうか」"));
    assert!(prompt.contains("本文の書き直し（段落リライト）は絶対にしない"));
    assert!(prompt.contains("意図的な演出でしょうか？"));
    assert!(prompt.contains("dialogue_ideas"));
}
