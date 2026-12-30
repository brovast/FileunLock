pub const CHARSET_LABELS: [&str; 23] = [
    "数字 (0-9)",
    "小写字母 (a-z)",
    "大写字母 (A-Z)",
    "字母 (a-z A-Z)",
    "符号 (!@#$...)",
    "小写字母 + 数字",
    "大写字母 + 数字",
    "小写字母 + 符号",
    "大写字母 + 符号",
    "数字 + 小写字母",
    "数字 + 大写字母",
    "符号 + 小写字母",
    "符号 + 大写字母",
    "小写 + 数字 + 大写",
    "大写 + 数字 + 小写",
    "小写 + 数字 + 符号",
    "大写 + 数字 + 符号",
    "小写 + 数字 + 符号 + 大写",
    "大写 + 数字 + 符号 + 小写",
    "全字符集",
    "数字 + 字母",
    "字母 + 数字",
    "自定义",
];

pub const CUSTOM_CHARSET_INDEX: usize = 22;

/// ASCII punctuation, identical to Python's `string.punctuation` and hashcat's `?s`.
pub const SYMBOLS: &str = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";

pub fn preset_chars(index: usize) -> Option<String> {
    let digits = "0123456789";
    let lower = "abcdefghijklmnopqrstuvwxyz";
    let upper = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let s = match index {
        0 => digits.to_string(),
        1 => lower.to_string(),
        2 => upper.to_string(),
        3 => format!("{lower}{upper}"),
        4 => SYMBOLS.to_string(),
        5 => format!("{lower}{digits}"),
        6 => format!("{upper}{digits}"),
        7 => format!("{lower}{SYMBOLS}"),
        8 => format!("{upper}{SYMBOLS}"),
        9 => format!("{digits}{lower}"),
        10 => format!("{digits}{upper}"),
        11 => format!("{SYMBOLS}{lower}"),
        12 => format!("{SYMBOLS}{upper}"),
        13 => format!("{lower}{digits}{upper}"),
        14 => format!("{upper}{digits}{lower}"),
        15 => format!("{lower}{digits}{SYMBOLS}"),
        16 => format!("{upper}{digits}{SYMBOLS}"),
        17 => format!("{lower}{digits}{SYMBOLS}{upper}"),
        18 => format!("{upper}{digits}{SYMBOLS}{lower}"),
        19 => format!("{lower}{upper}{digits}{SYMBOLS}"),
        20 => format!("{digits}{lower}{upper}"),
        21 => format!("{lower}{upper}{digits}"),
        _ => return None,
    };
    Some(s)
}

/// The hashcat built-in mask equivalent of a preset charset (None for custom).
pub fn preset_hashcat_mask(index: usize) -> Option<&'static str> {
    match index {
        0 => Some("?d"),
        1 => Some("?l"),
        2 => Some("?u"),
        3 => Some("?l?u"),
        4 => Some("?s"),
        5 => Some("?l?d"),
        6 => Some("?u?d"),
        7 => Some("?l?s"),
        8 => Some("?u?s"),
        9 => Some("?d?l"),
        10 => Some("?d?u"),
        11 => Some("?s?l"),
        12 => Some("?s?u"),
        13 => Some("?l?d?u"),
        14 => Some("?u?d?l"),
        15 => Some("?l?d?s"),
        16 => Some("?u?d?s"),
        17 => Some("?l?d?s?u"),
        18 => Some("?u?d?s?l"),
        19 => Some("?a"),
        20 => Some("?d?l?u"),
        21 => Some("?l?u?d"),
        _ => None,
    }
}

pub fn dedup_chars(input: &str) -> Vec<char> {
    let mut out = Vec::new();
    for ch in input.chars() {
        if !out.contains(&ch) {
            out.push(ch);
        }
    }
    out
}
