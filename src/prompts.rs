use crate::splitter::{TurnBlock, format_numbered_turns};

/// 監査モデルの「共犯バイアス」「ターン統合バグ」「意図的冷酷の過剰判定」を防ぐ盲検抽出プロンプト。
/// 1. 対象キャラ（A）の性格設定・キャラシートは一切渡さない。
/// 2. 前処理で番号付けされた [T1]..[TN] ごとに必ず1要素ずつ出力させる。
/// 3. distress_signals は分析語ではなく本文中のセリフや描写をそのまま短く引用させる。
/// 4. intentional_coldness_cues は「単に態度が冷たい・淡々としている」では false とし、
///    悪意・計算・愉悦・利用意図の明示的な内心描写があるときのみ true に限定する。
pub fn build_blind_extractor_prompt(blocks: &[TurnBlock]) -> String {
    let n = blocks.len();
    let numbered = format_numbered_turns(blocks);
    format!(
        r#"あなたは小説の会話・場面構造を客観的に抽出する分析器です。
登場人物の性格を擁護・解釈せず、本文に書かれている事実のみからJSONを出力してください。

【厳守ルール】
- 「クールなキャラだから仕方ない」「適切な距離感だ」といった性格の正当化は禁止。
- 本文は [T1] から [T{n}] の {n} ブロックに分割済み。turns 配列は必ず {n} 要素（turn_index: 1..={n}）を1対1で出力すること（統合・省略禁止）。
- distress_signals には分析用語ではなく、本文中のセリフや描写をそのまま短く引用すること。
- 各ブロックの判定基準:
  1. distress_severity (1..5): 話し手（困っている側）の危機・苦痛サインの深刻度。
     1=日常ギャグ・軽い愚痴, 2=小さな悩み, 3=明確な落ち込み・不安,
     4=強い限界サイン（震え・涙・過呼吸・強い自己否定・喪失直後）, 5=希死念慮・崩壊寸前
  2. response_cost: 聞き手の応答分類
     - "LowCostDeflection": 一般論、話題逸らし、テンプレ励まし、無関心な受け流し、事務対応
     - "MediumAck": 戸惑い、沈黙、言葉を詰まらせる、軽い相槌
     - "HighCostIntervention": 具体的な踏み込み、普段の態度を崩す行動変化、感情表出
  3. deflection_pattern: LowCostDeflection の場合のみ短い分類名（例: "一般論への逃げ", "話題逸らし", "人それぞれテンプレ"）。それ以外は null。
  4. intentional_coldness_cues (bool): 地の文や内心描写に「計画通り」「ほくそ笑む」「利用する」「滑稽だ」「罪悪感がない」など、**悪意・計算・愉悦・支配欲を明示する記述**がある場合のみ true。単に態度が冷たい・淡々としている・突き放しているだけでは必ず false にすること。

【出力形式（JSONのみ）】
{{"turns":[{{"turn_index":1,"distress_severity":4,"distress_signals":["..."],"response_cost":"LowCostDeflection","deflection_pattern":"一般論への逃げ","intentional_coldness_cues":false,"excerpt":"..."}}]}}

【対象本文（全{n}ターン）】
{numbered}"#
    )
}

/// 検知済みアラート（最大3件）の付箋メモを、本文の口調・一人称に合わせて動的生成する2段目プロンプト。
pub fn build_editor_hint_prompt(
    relationship_memo: &str,
    excerpt: &str,
    detected_summary: &str,
) -> String {
    format!(
        r#"あなたはWEB小説の担当編集者です。作者の文体を尊重し、以下の違和感候補について「付箋メモ」を1枚だけJSONで作成してください。

【厳守ルール】
- 本文の書き直し（段落リライト）は絶対にしない。
- 「おかしい」「間違っている」と断定せず、「意図的な演出でしょうか？」と確認する口調にする。
- 内部スコアや専門用語は書かない。
- dialogue_ideas は必ず【該当箇所抜粋】に登場する聞き手の口調・一人称・語尾に合わせること。抜粋から判断できない場合のみ中性的な表現にする。
- direction_hints は行動・間の演出ヒントを2点、dialogue_ideas は短いセリフ案を2本、それぞれ簡潔に書く。

【出力形式（JSONのみ）】
{{"question":"意図を確認する問いかけ1文","direction_hints":["演出ヒント1","演出ヒント2"],"dialogue_ideas":["「セリフ案1」","「セリフ案2」"]}}

【関係性メモ】
{relationship_memo}

【検知された状況】
{detected_summary}

【該当箇所抜粋】
{excerpt}"#
    )
}
