use crate::gate::{ResponseCost, TurnExtraction};

#[derive(Debug, Clone, PartialEq)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    pub fn get(&self, key: &str) -> Option<&JsonVal> {
        match self {
            JsonVal::Obj(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            JsonVal::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
    pub fn as_u64(&self) -> Option<u64> {
        match self {
            JsonVal::Num(n)
                if n.is_finite() && *n >= 0.0 && n.fract() == 0.0 && *n <= (u64::MAX as f64) =>
            {
                Some(*n as u64)
            }
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            JsonVal::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&[JsonVal]> {
        match self {
            JsonVal::Arr(a) => Some(a.as_slice()),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(JsonVal::Str),
            Some(b't') => self.expect_lit("true").map(|_| JsonVal::Bool(true)),
            Some(b'f') => self.expect_lit("false").map(|_| JsonVal::Bool(false)),
            Some(b'n') => self.expect_lit("null").map(|_| JsonVal::Null),
            Some(b'-') | Some(b'0'..=b'9') => self.parse_num(),
            other => Err(format!("Unexpected byte {:?} at {}", other, self.pos)),
        }
    }

    fn expect_lit(&mut self, lit: &str) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit.as_bytes()) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("Expected '{lit}' at {}", self.pos))
        }
    }

    fn parse_num(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|e| e.to_string())?;
        let n: f64 = s.parse().map_err(|_| format!("Invalid number '{s}'"))?;
        Ok(JsonVal::Num(n))
    }

    fn parse_str(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("Expected '\"' at {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                if self.pos >= self.bytes.len() {
                    return Err("Unterminated escape".to_string());
                }
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000C}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        if self.pos + 4 > self.bytes.len() {
                            return Err("Truncated \\u escape".to_string());
                        }
                        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                            .map_err(|e| e.to_string())?;
                        let code = u32::from_str_radix(hex, 16)
                            .map_err(|_| format!("Invalid unicode escape \\u{hex}"))?;
                        self.pos += 4;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    other => return Err(format!("Unknown escape \\{}", other as char)),
                }
            } else {
                let rest =
                    std::str::from_utf8(&self.bytes[self.pos..]).map_err(|e| e.to_string())?;
                let ch = rest.chars().next().ok_or("EOF in string")?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("Unterminated string".to_string())
    }

    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.pos += 1;
                return Ok(JsonVal::Arr(items));
            }
            items.push(self.parse_val()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonVal::Arr(items));
                }
                other => {
                    return Err(format!(
                        "Expected ',' or ']' at {}, got {:?}",
                        self.pos, other
                    ));
                }
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.pos += 1;
                return Ok(JsonVal::Obj(entries));
            }
            let key = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("Expected ':' at {}", self.pos));
            }
            self.pos += 1;
            let val = self.parse_val()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonVal::Obj(entries));
                }
                other => {
                    return Err(format!(
                        "Expected ',' or '}}' at {}, got {:?}",
                        self.pos, other
                    ));
                }
            }
        }
    }
}

/// Markdown の ```json ... ``` フェンスや前後テキストから最外JSONオブジェクトを抜き出してパースする
pub fn parse_json_from_llm(raw: &str) -> Result<JsonVal, String> {
    let start = raw
        .find('{')
        .ok_or_else(|| "No JSON object found in output".to_string())?;
    let end = raw
        .rfind('}')
        .ok_or_else(|| "No closing '}' found in output".to_string())?;
    if end < start {
        return Err("Malformed JSON braces".to_string());
    }
    let slice = &raw[start..=end];
    let mut p = Parser::new(slice);
    p.parse_val()
}

/// JSON配列（turns）を TurnExtraction へ変換し、expected_turn_count との 1対1 一致を検証する
pub fn parse_and_validate_turns(
    obj: &JsonVal,
    expected_turn_count: usize,
) -> Result<Vec<TurnExtraction>, String> {
    let arr = obj
        .get("turns")
        .and_then(JsonVal::as_arr)
        .ok_or_else(|| "Missing 'turns' array".to_string())?;

    if arr.len() != expected_turn_count {
        return Err(format!(
            "Turn cardinality mismatch: expected {}, got {}",
            expected_turn_count,
            arr.len()
        ));
    }

    let mut out = Vec::with_capacity(arr.len());
    for (idx, item) in arr.iter().enumerate() {
        let turn_index = item
            .get("turn_index")
            .or_else(|| item.get("turn"))
            .and_then(JsonVal::as_u64)
            .ok_or_else(|| format!("Missing turn_index at element {idx}"))?
            as usize;

        if turn_index != idx + 1 {
            return Err(format!(
                "Turn index order mismatch: expected {}, got {}",
                idx + 1,
                turn_index
            ));
        }

        let severity = item
            .get("distress_severity")
            .and_then(JsonVal::as_u64)
            .ok_or_else(|| format!("Missing distress_severity at T{turn_index}"))?;
        if !(1..=5).contains(&severity) {
            return Err(format!(
                "Out-of-range distress_severity {severity} at T{turn_index}"
            ));
        }

        let cost_str = item
            .get("response_cost")
            .and_then(JsonVal::as_str)
            .ok_or_else(|| format!("Missing response_cost at T{turn_index}"))?;
        let response_cost = match cost_str {
            "LowCostDeflection" => ResponseCost::LowCostDeflection,
            "MediumAck" => ResponseCost::MediumAck,
            "HighCostIntervention" => ResponseCost::HighCostIntervention,
            other => return Err(format!("Invalid response_cost '{other}' at T{turn_index}")),
        };

        let intentional_coldness_cues = item
            .get("intentional_coldness_cues")
            .and_then(JsonVal::as_bool)
            .ok_or_else(|| format!("Missing intentional_coldness_cues at T{turn_index}"))?;

        let distress_signals = item
            .get("distress_signals")
            .and_then(JsonVal::as_arr)
            .map(|a| {
                a.iter()
                    .filter_map(JsonVal::as_str)
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        let deflection_pattern = item
            .get("deflection_pattern")
            .and_then(JsonVal::as_str)
            .filter(|s| !s.trim().is_empty() && *s != "null" && *s != "none")
            .map(|s| s.to_string());

        let excerpt = item
            .get("excerpt")
            .and_then(JsonVal::as_str)
            .unwrap_or("")
            .to_string();

        out.push(TurnExtraction {
            turn_index,
            distress_severity: severity as u8,
            distress_signals,
            response_cost,
            deflection_pattern,
            intentional_coldness_cues,
            excerpt,
        });
    }

    Ok(out)
}

/// 2段目の動的付箋メモ生成パスが返す構造化ヒント。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DynamicHint {
    pub question: String,
    pub direction_hints: Vec<String>,
    pub dialogue_ideas: Vec<String>,
}

/// 動的付箋JSONを検証し、空欄や件数超過を弾く（失敗時は呼び出し側でテンプレへフォールバック）。
pub fn parse_and_validate_hint(val: &JsonVal) -> Result<DynamicHint, String> {
    let question = val
        .get("question")
        .and_then(JsonVal::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "Missing or empty question".to_string())?
        .to_string();

    let extract_non_empty = |key: &str| -> Result<Vec<String>, String> {
        let arr = val
            .get(key)
            .and_then(JsonVal::as_arr)
            .ok_or_else(|| format!("Missing array field '{key}'"))?;
        let items: Vec<String> = arr
            .iter()
            .filter_map(JsonVal::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .take(2)
            .map(|s| s.to_string())
            .collect();
        if items.is_empty() {
            return Err(format!(
                "Field '{key}' must contain at least 1 non-empty item"
            ));
        }
        Ok(items)
    };

    let direction_hints = extract_non_empty("direction_hints")?;
    let dialogue_ideas = extract_non_empty("dialogue_ideas")?;

    Ok(DynamicHint {
        question,
        direction_hints,
        dialogue_ideas,
    })
}
