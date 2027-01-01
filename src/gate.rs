#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relationship {
    /// 親友・恋人・家族・相棒・信頼関係のある先輩後輩など
    Close,
    /// 顔見知り・同僚・クラスメイト
    Acquaintance,
    /// 初対面・他人・事務的窓口
    Distant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResponseCost {
    /// 受け流し・一般論・話題逸らし・テンプレ励まし
    LowCostDeflection,
    /// 軽い相槌・戸惑い・一時停止
    MediumAck,
    /// 踏み込み・行動変化・感情表出・殻を破る介入
    HighCostIntervention,
}

/// 盲検抽出パス（キャラの性格設定を一切渡さないLLMパス）が返すターン単位の構造化評価
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnExtraction {
    pub turn_index: usize,
    /// 相手（B）が発している危機・苦痛サインの深刻度 (1..=5)
    pub distress_severity: u8,
    /// 根拠となった本文中のサイン抜粋
    pub distress_signals: Vec<String>,
    /// 対象キャラ（A）の応答コスト分類
    pub response_cost: ResponseCost,
    /// 受け流しパターン分類（反復検知用）
    pub deflection_pattern: Option<String>,
    /// 地の文や視点描写が「意図的な悪意・共感欠如（サイコパス演出）」を明示しているか
    pub intentional_coldness_cues: bool,
    /// 該当ターンの抜粋
    pub excerpt: String,
}

#[derive(Debug, Clone)]
pub struct GateConfig {
    pub severity_threshold: u8,
    pub min_consecutive_deflections: usize,
    pub loop_min_count: usize,
    pub loop_severity_floor: u8,
    pub max_alerts_per_episode: usize,
}

impl Default for GateConfig {
    fn default() -> Self {
        Self {
            severity_threshold: 4,
            min_consecutive_deflections: 2,
            loop_min_count: 3,
            loop_severity_floor: 3,
            max_alerts_per_episode: 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    /// 深刻な危機サインに対して親密キャラが低コスト受け流しを連続している（広義の松本人志現象）
    EmotionalGap,
    /// 同じ型の受け流し構文が3回以上反復されている
    DeflectionLoop,
}

#[derive(Debug, Clone)]
pub struct EditorStickyNote {
    pub kind: AlertKind,
    pub turn_start: usize,
    pub turn_end: usize,
    pub priority_score: u32,
    /// 断定せず作者の意図を確認する問いかけ文（スコア生値は出さない）
    pub question: String,
    /// 行動・間の取り方の演出ヒント
    pub direction_hints: Vec<String>,
    /// 短いセリフ案（最大2パターン・全文置換はしない）
    pub dialogue_ideas: Vec<String>,
}

/// 決定論的 Hybrid Gate: 盲検抽出結果から「温度差硬直」と「受け流しループ」を判定する
pub fn evaluate_episode(
    relationship: Relationship,
    author_declared_intentional_coldness: bool,
    turns: &[TurnExtraction],
    cfg: &GateConfig,
) -> Vec<EditorStickyNote> {
    if author_declared_intentional_coldness {
        return Vec::new();
    }

    let mut alerts: Vec<EditorStickyNote> = Vec::new();

    // 1. 温度差硬直（EmotionalGap）の決定論的検知
    if relationship == Relationship::Close {
        let mut streak_start: Option<usize> = None;
        let mut streak_len: usize = 0;
        let mut max_sev: u8 = 0;
        let mut collected_signals: Vec<String> = Vec::new();

        let flush_streak = |alerts: &mut Vec<EditorStickyNote>,
                            start: Option<usize>,
                            end: usize,
                            len: usize,
                            sev: u8,
                            signals: &[String]| {
            if let Some(s) = start {
                if len >= cfg.min_consecutive_deflections {
                    let sig_text = if signals.is_empty() {
                        "深刻な限界サイン".to_string()
                    } else {
                        signals
                            .iter()
                            .take(2)
                            .map(|x| format!("「{x}」"))
                            .collect::<Vec<_>>()
                            .join("・")
                    };
                    alerts.push(EditorStickyNote {
                        kind: AlertKind::EmotionalGap,
                        turn_start: s,
                        turn_end: end,
                        priority_score: (sev as u32) * 100 + (len as u32) * 10,
                        question: format!(
                            "相手が{}といった限界サインを出していますが、{}ターン続けて日常トーンで受け流しています。意図的な突き放しでしょうか？",
                            sig_text, len
                        ),
                        direction_hints: vec![
                            "返事の前に『言葉が詰まる』『カップを置く手が止まる』など、一瞬だけ普段のペースが崩れる間を入れる".to_string(),
                            "正論や一般論を言いかけて飲み込み、相手の目線や呼吸に意識を向けさせる".to_string(),
                        ],
                        dialogue_ideas: vec![
                            "「……いや、ごめん。今の、聞き流せなかった」".to_string(),
                            "「普段は踏み込まない主義だけど、今の顔を見て黙ってろってのは無理だ」".to_string(),
                        ],
                    });
                }
            }
        };

        for t in turns {
            let qualifies = !t.intentional_coldness_cues
                && t.distress_severity >= cfg.severity_threshold
                && t.response_cost == ResponseCost::LowCostDeflection;

            if qualifies {
                if streak_start.is_none() {
                    streak_start = Some(t.turn_index);
                }
                streak_len += 1;
                max_sev = max_sev.max(t.distress_severity);
                for sig in &t.distress_signals {
                    if !collected_signals.contains(sig) {
                        collected_signals.push(sig.clone());
                    }
                }
            } else {
                if let Some(s) = streak_start {
                    flush_streak(
                        &mut alerts,
                        Some(s),
                        t.turn_index.saturating_sub(1),
                        streak_len,
                        max_sev,
                        &collected_signals,
                    );
                }
                streak_start = None;
                streak_len = 0;
                max_sev = 0;
                collected_signals.clear();
            }
        }
        if let Some(s) = streak_start {
            let end = turns.last().map(|t| t.turn_index).unwrap_or(s);
            flush_streak(
                &mut alerts,
                Some(s),
                end,
                streak_len,
                max_sev,
                &collected_signals,
            );
        }
    }

    // 2. 受け流し反復ループ（DeflectionLoop）の決定論的検知
    let mut loop_turns: Vec<usize> = Vec::new();
    let mut loop_max_sev: u8 = 0;
    for t in turns {
        if !t.intentional_coldness_cues
            && t.distress_severity >= cfg.loop_severity_floor
            && t.response_cost == ResponseCost::LowCostDeflection
            && t.deflection_pattern
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
        {
            loop_turns.push(t.turn_index);
            loop_max_sev = loop_max_sev.max(t.distress_severity);
        }
    }
    if loop_turns.len() >= cfg.loop_min_count {
        let start = *loop_turns.first().unwrap();
        let end = *loop_turns.last().unwrap();
        let already_covered = alerts
            .iter()
            .any(|a| a.turn_start <= start && a.turn_end >= end);
        if !already_covered {
            alerts.push(EditorStickyNote {
                kind: AlertKind::DeflectionLoop,
                turn_start: start,
                turn_end: end,
                priority_score: (loop_max_sev as u32) * 80 + (loop_turns.len() as u32) * 15,
                question: format!(
                    "同じような受け流し表現が{}回続いています。キャラの癖として強調する意図でしょうか？",
                    loop_turns.len()
                ),
                direction_hints: vec![
                    "2回目以降の受け流しをセリフではなく『視線を逸らす』『話題を変えようとして失敗する』など行動描写に変える".to_string(),
                    "相手側（B）から『またそうやって流すんだね』とツッコミを入れさせ、停滞を割る".to_string(),
                ],
                dialogue_ideas: vec![
                    "「……同じことしか言えない俺も、大概だな」".to_string(),
                    "「待って。今のは流すところじゃなかった」".to_string(),
                ],
            });
        }
    }

    alerts.sort_by(|a, b| b.priority_score.cmp(&a.priority_score));
    alerts.truncate(cfg.max_alerts_per_episode);
    alerts
}
