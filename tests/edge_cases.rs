use fusen_editor::json_parser::{parse_and_validate_hint, parse_and_validate_turns, parse_json_from_llm};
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
    let input = "「『もういい』って意味じゃないだろ」\n（うるさいな……）\n「黙ってろ」\n「分かったよ」";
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
    assert!(blocks.len() >= 2, "expected chunking at 600-char boundary, got {}", blocks.len());
    assert!(blocks.iter().enumerate().all(|(i, b)| b.turn_index == i + 1));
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

    let missing_direction = parse_json_from_llm(
        r#"{"question": "意図的ですか？", "dialogue_ideas": ["「ごめん」"]}"#,
    )
    .unwrap();
    assert!(parse_and_validate_hint(&missing_direction).is_err());

    let empty_arrays = parse_json_from_llm(
        r#"{"question": "意図的ですか？", "direction_hints": [], "dialogue_ideas": []}"#,
    )
    .unwrap();
    assert!(parse_and_validate_hint(&empty_arrays).is_err());
}
