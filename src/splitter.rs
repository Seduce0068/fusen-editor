#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnBlock {
    pub turn_index: usize,
    pub text: String,
}

/// 決定論的ターン分割器:
/// 本文の非空行を「発話＋応答の2行1組」で [T1], [T2], ... に番号付けする。
/// 奇数行が末尾に余った場合は直前ターンに結合する。
pub fn split_into_turns(episode_text: &str) -> Vec<TurnBlock> {
    let lines: Vec<&str> = episode_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();

    if lines.is_empty() {
        return Vec::new();
    }

    let mut blocks: Vec<TurnBlock> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let turn_index = blocks.len() + 1;
        if i + 1 < lines.len() {
            blocks.push(TurnBlock {
                turn_index,
                text: format!("{}\n{}", lines[i], lines[i + 1]),
            });
            i += 2;
        } else if let Some(last) = blocks.last_mut() {
            last.text.push('\n');
            last.text.push_str(lines[i]);
            i += 1;
        } else {
            blocks.push(TurnBlock {
                turn_index,
                text: lines[i].to_string(),
            });
            i += 1;
        }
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
