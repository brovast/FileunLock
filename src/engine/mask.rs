use super::charset::{dedup_chars, SYMBOLS};

#[derive(Clone, Debug)]
pub struct MaskPattern {
    positions: Vec<Vec<char>>,
    pub total: u128,
    pub normalized: String,
}

fn all_printable() -> Vec<char> {
    let mut s = String::from("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789");
    s.push_str(SYMBOLS);
    dedup_chars(&s)
}

pub fn parse_mask(mask: &str) -> Result<MaskPattern, String> {
    let chars: Vec<char> = mask.chars().collect();
    let mut positions: Vec<Vec<char>> = Vec::new();
    let mut normalized = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '?' {
            if i + 1 >= chars.len() {
                return Err("掩码以 ? 结尾，缺少占位符".into());
            }
            let t = chars[i + 1];
            let set: Vec<char> = match t {
                'l' => "abcdefghijklmnopqrstuvwxyz".chars().collect(),
                'u' => "ABCDEFGHIJKLMNOPQRSTUVWXYZ".chars().collect(),
                'd' => "0123456789".chars().collect(),
                's' => dedup_chars(SYMBOLS),
                'a' => all_printable(),
                '?' => vec!['?'],
                _ => {
                    return Err(format!(
                        "未知的掩码占位符 ?{t}（支持 ?l ?u ?d ?s ?a ??）"
                    ));
                }
            };
            positions.push(set);
            normalized.push('?');
            normalized.push(t);
            i += 2;
        } else {
            positions.push(vec![c]);
            normalized.push(c);
            i += 1;
        }
    }
    if positions.is_empty() {
        return Err("掩码不能为空".into());
    }
    let mut total: u128 = 1;
    for p in &positions {
        total = total.saturating_mul(p.len() as u128);
    }
    Ok(MaskPattern {
        positions,
        total,
        normalized,
    })
}

impl MaskPattern {
    pub fn candidate(&self, mut index: u128) -> String {
        let mut digits = vec![0usize; self.positions.len()];
        for i in (0..self.positions.len()).rev() {
            let radix = self.positions[i].len() as u128;
            digits[i] = (index % radix) as usize;
            index /= radix;
        }
        let mut out = String::with_capacity(self.positions.len());
        for (i, d) in digits.iter().enumerate() {
            out.push(self.positions[i][*d]);
        }
        out
    }
}
