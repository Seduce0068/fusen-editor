#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnBlock {
    pub turn_index: usize,
    pub text: String,
}

const MAX_TURN_CHARS: usize = 600;

fn is_dialogue_line(line: &str) -> bool {
    line.contains('「') || line.contains('『') || line.starts_with('（')
}

/// 決定論的ターン分割器（WEB小説の会話＋地の文対応）:
/// - 会話行（`「` / `『` を含む行、または `（` で始まる内心行）を **発話＋応答の2発話で1ターン** に束ねる。
/// - 発話の直後に続く地の文・行動描写は、次の発話が来るまで同じターンに吸収する（2発話後の反応描写も同一ターンに残す）。
/// - 長大な地の文のみが続く場面は `MAX_TURN_CHARS`（600文字）付近で安全に分割する。
/// - 末尾が地の文のみで発話を含まない場合は直前ターンへ結合する。
pub fn split_into_turns(episode_text: &str) -> Vec<TurnBlock> {
    let lines: Vec<&str> = episode_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    if lines.is_empty() {
        return Vec::new();
    }

    let total_dialogue = lines.iter().filter(|l| is_dialogue_line(l)).count();
    let mut blocks: Vec<TurnBlock> = Vec::new();

    if total_dialogue < 2 {
        // 会話がほぼ無い地の文中心の場面は文字数予算で分割
        let mut buf: Vec<&str> = Vec::new();
        let mut buf_chars = 0usize;
        for line in lines {
            let line_chars = line.chars().count();
            if !buf.is_empty() && buf_chars + line_chars > MAX_TURN_CHARS {
                blocks.push(TurnBlock {
                    turn_index: blocks.len() + 1,
                    text: buf.join("\n"),
                });
                buf.clear();
                buf_chars = 0;
            }
            buf.push(line);
            buf_chars += line_chars;
        }
        if !buf.is_empty() {
            blocks.push(TurnBlock {
                turn_index: blocks.len() + 1,
                text: buf.join("\n"),
            });
        }
        return blocks;
    }

    let mut buf: Vec<&str> = Vec::new();
    let mut dialogues_in_buf = 0usize;
    let mut buf_chars = 0usize;

    for line in lines {
        let is_dlg = is_dialogue_line(line);
        let line_chars = line.chars().count();

        if is_dlg && dialogues_in_buf >= 2 {
            blocks.push(TurnBlock {
                turn_index: blocks.len() + 1,
                text: buf.join("\n"),
            });
            buf.clear();
            dialogues_in_buf = 0;
            buf_chars = 0;
        } else if !is_dlg
            && !buf.is_empty()
            && dialogues_in_buf == 0
            && buf_chars + line_chars > MAX_TURN_CHARS
        {
            blocks.push(TurnBlock {
                turn_index: blocks.len() + 1,
                text: buf.join("\n"),
            });
            buf.clear();
            buf_chars = 0;
        }

        if is_dlg {
            dialogues_in_buf += 1;
        }
        buf.push(line);
        buf_chars += line_chars;
    }

    if !buf.is_empty() {
        if dialogues_in_buf == 0 {
            if let Some(last) = blocks.last_mut() {
                last.text.push('\n');
                last.text.push_str(&buf.join("\n"));
                return blocks;
            }
        }
        blocks.push(TurnBlock {
            turn_index: blocks.len() + 1,
            text: buf.join("\n"),
        });
    }

    blocks
}

pub fn format_numbered_turns(blocks: &[TurnBlock]) -> String {
    blocks
        .iter()
        .map(|b| format!("[T{}]\n{}", b.turn_index, b.text))
        .collect::<Vec<_>>()
        .join("\n\n")
}
