/// A curated list of widely used weak passwords and common Chinese-style patterns.
pub const COMMON_PASSWORDS: &[&str] = &[
    "123456", "password", "123456789", "12345678", "12345", "qwerty", "abc123", "111111",
    "1234567890", "123123", "admin", "000000", "888888", "666666", "5201314", "1234567",
    "1234", "123321", "666888", "woaini", "woaini1314", "a123456", "a123456789", "abc123456",
    "123qwe", "1qaz2wsx", "qwe123", "qwerty123", "qwertyuiop", "asdfghjkl", "zxcvbnm",
    "1q2w3e4r", "1q2w3e", "q1w2e3r4", "qazwsx", "zaq12wsx", "asdf1234", "qweasdzxc",
    "iloveyou", "letmein", "welcome", "monkey", "dragon", "master", "sunshine", "princess",
    "football", "baseball", "shadow", "superman", "batman", "trustno1", "whatever", "freedom",
    "hello123", "hello", "test123", "test", "guest", "root", "toor", "pass", "passw0rd",
    "p@ssw0rd", "p@ssword", "password1", "password123", "password!", "Password1", "Password123",
    "Admin123", "admin123", "admin888", "admin@123", "root123", "root1234", "changeme",
    "secret", "secret123", "mypassword", "login", "welcome1", "welcome123", "access", "computer",
    "internet", "samsung", "huawei", "xiaomi", "apple", "google", "microsoft", "windows",
    "linux", "ubuntu", "android", "iphone", "ipad", "macbook", "office", "email", "qq123456",
    "wechat", "tencent", "taobao", "alipay", "baidu", "sina", "163", "126", "139", "13800138000",
    "110110", "112233", "121212", "131313", "1314520", "1314521", "1314", "520520", "521521",
    "520", "521", "1314", "7758258", "7758521", "594230", "045692", "201314", "201520",
    "1988", "1989", "1990", "1991", "1992", "1993", "1994", "1995", "1996", "1997", "1998",
    "1999", "2000", "2001", "2002", "2003", "2004", "2005", "2006", "2007", "2008", "2009",
    "2010", "2011", "2012", "2013", "2014", "2015", "2016", "2017", "2018", "2019", "2020",
    "2021", "2022", "2023", "2024", "2025", "2026", "19880101", "19900101", "19910101",
    "19920101", "19930101", "19940101", "19950101", "19960101", "19970101", "19980101",
    "19990101", "20000101", "20010101", "20020101", "20030101", "20040101", "20050101",
    "010101", "020202", "030303", "040404", "050505", "060606", "070707", "080808", "090909",
    "101010", "121314", "123654", "123789", "147258", "147258369", "159357", "258369",
    "369258", "456789", "567890", "654321", "987654", "987654321", "0123456789", "0987654321",
    "1234554321", "123456a", "123456aa", "123456abc", "abc12345", "abcdef", "abcdefg",
    "abc1234", "abcd1234", "a1b2c3", "a1b2c3d4", "aa123456", "aa123456789", "woaini520",
    "woaini123", "woaini521", "woainima", "woshishui", "wodemima", "mima123", "mima123456",
    "cheng123", "zhang123", "wang123", "li123456", "liu123456", "yang123", "huang123",
    "zhao123", "wu123456", "zhou123", "xu123456", "sun123456", "ma123456", "zhu123456",
    "hu123456", "guo123456", "he123456", "gao123456", "lin123456", "luo123456", "zheng123",
    "liang123", "xie123456", "song123", "tang123", "xu123456", "han123456", "feng123456",
    "deng123", "cao123456", "peng123", "zeng123", "xiao123", "tian123", "dong123", "pan123456",
    "yuan123", "cai123456", "jiang123", "yu123456", "du123456", "ye123456", "cheng123456",
    "su123456", "wei123456", "lv123456", "ding123", "ren123456", "shen123", "yao123456",
    "lu123456", "jiang123456", "cui123", "zhong123", "tan123456", "wang123456", "li123123",
    "woaini", "woaini1314520", "woaini1314521", "woaini5201314", "1314520abc", "5201314abc",
    "qwer1234", "qwer123", "asdfgh", "asdfghjkl", "zxcvbn", "zxcvbnm123", "qazxsw", "qweasd",
    "qweqwe", "asdasd", "zxczxc", "123qweasd", "qweasdzxc123", "q1w2e3r4t5", "1q2w3e4r5t",
    "!QAZ2wsx", "1qaz@wsx", "1qaz2wsx3edc", "qazwsxedc", "qweasdzxc", "asdfzxcv", "zxcasdqwe",
    "qwerty123456", "qwerty1", "qwerty!", "qwerty@123", "qwe123456", "abc123456789",
    "a12345678", "a1234567", "a1234567890", "abc123!", "abc123456!", "Abc123456", "Abc123!",
    "Aa123456", "Aa123456!", "Aa123456789", "Qwer1234", "Qwerty123", "Admin@123", "Root@123",
    "Welcome@123", "Pass@123", "P@ssw0rd123", "Test@123", "test@123", "test1234", "test12345",
    "guest123", "guest1234", "user123", "user1234", "user@123", "temp123", "temp1234",
    "123456789a", "123456789A", "123456789!", "123456789@", "123456789#", "123456789*",
    "12345678!", "12345678@", "12345678#", "1234567!", "1234567@", "123456!", "123456@",
    "123456#", "123456$", "123456%", "123456&", "123456*", "11111111", "22222222", "33333333",
    "44444444", "55555555", "66666666", "77777777", "88888888", "99999999", "00000000",
    "111111111", "222222222", "888888888", "666666666", "12345678910", "12345678911",
    "12345678912", "12345678900", "11223344", "1122334455", "12341234", "12344321", "43211234",
    "56785678", "87654321", "88889999", "99998888", "77778888", "66667777", "55556666",
    "11112222", "22223333", "33334444", "44445555", "13131313", "14141414", "15151515",
    "16161616", "17171717", "18181818", "19191919", "20202020", "21212121", "24242424",
    "31313131", "520520520", "13145201314", "a5201314", "5201314a", "5201314520",
    "woaini1314520", "love5201314", "iloveyou520", "520woaini", "1314woaini", "521woaini",
    "woaiwojia", "woaiwodejia", "woshinibaba", "nishishui", "nihaoma", "nihaowoshishui",
    "mimamima", "mima", "denglu", "adminadmin", "admin123456", "admin1234", "adminadmin123",
    "administrator", "administrator123", "system", "system123", "manager", "manager123",
    "superadmin", "superuser", "operator", "service", "service123", "support", "support123",
    "backup", "backup123", "oracle", "oracle123", "mysql", "mysql123", "postgres", "redis",
    "docker", "kubernetes", "devops", "developer", "development", "production", "staging",
    "qwertyuiop123", "asdfghjkl123", "zxcvbnm1234", "qazwsx123", "zaq12wsx3edc", "1qazxsw2",
    "1qaz2wsx!", "1qaz2wsx@", "1qaz2wsx#", "qwer4321", "qwer123456", "qwer!@#$", "qweasdzxc123",
    "asdfgh123", "asdf123", "asdf123456", "zxcvbn123", "zxcvbnm1", "zxcvbnm!", "qazwsxedc123",
    "poiuytrewq", "lkjhgfdsa", "mnbvcxz", "0987654321", "0.123456789", "qwertyuiopasdfghjkl",
    "abcdefgh", "abcdefghij", "abcd123456", "abcd12345678", "abc12345678", "abc123123",
    "abcabcabc", "abcabc", "aabbcc", "aabbccdd", "a1a2a3a4", "a123456b", "a111111", "a000000",
    "aaaaaa", "aaaaaaa", "aaaaaaaa", "bbbbbb", "bbbbbbbb", "cccccc", "dddddd", "eeeeee",
    "ffffff", "gggggg", "hhhhhh", "iiiiii", "jjjjjj", "kkkkkk", "llllll", "mmmmmm", "nnnnnn",
    "oooooo", "pppppp", "qqqqqq", "rrrrrr", "ssssss", "tttttt", "uuuuuu", "vvvvvv", "wwwwww",
    "xxxxxx", "yyyyyy", "zzzzzz", "qwertyui", "qwertyuio", "asdfghjk", "zxcvbnma", "qweasdzxc1",
    "1q2w3e4r5t6y", "1q2w3e4r5t6y7u", "qazwsxedcrfv", "qazwsxedcrfvtgb", "qweasdzxcrtyfghvbn",
    "asdfghjklzxcvbnm", "qwertyuiopasdfghjklzxcvbnm", "0123456789a", "0123456789abc",
    "0123456789!", "123456789q", "123456789qwe", "123456789abc", "abc1234567890", "a1234567890",
    "a12345678!", "a12345678@", "123456a!", "123456a@", "123456a#", "123456abc!", "abc123!@#",
    "qwe123!@#", "qweasd123", "qweasd123456", "asd123456", "asd123!@#", "zxc123456", "zxc123!@#",
    "asdfghjkl;", "qwertyuiop[", "zxcvbnm,.", "123456789.", "123456789-", "123456789_",
    "qazwsx!@#", "1qaz!QAZ", "2wsx@WSX", "3edc#EDC", "4rfv$RFV", "5tgb%TGB",
];

pub fn common_passwords() -> Vec<String> {
    COMMON_PASSWORDS.iter().map(|s| s.to_string()).collect()
}

/// Expand each base word with common suffixes, years and capitalization.
pub fn expand_variants(words: &[String]) -> Vec<String> {
    use std::collections::HashSet;
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    let mut push = |w: String| {
        if seen.insert(w.clone()) {
            out.push(w);
        }
    };
    for w in words {
        if w.is_empty() {
            continue;
        }
        push(w.clone());
        let mut chars = w.chars();
        if let Some(first) = chars.next()
            && first.is_ascii_lowercase()
        {
            let mut cap = first.to_ascii_uppercase().to_string();
            cap.push_str(chars.as_str());
            push(cap);
        }
        for suffix in ["!", "@", "#", "123", "1234", "123456"] {
            push(format!("{w}{suffix}"));
        }
        for year in 2018..=2026 {
            push(format!("{w}{year}"));
        }
    }
    out
}
/// Ordered candidate prefix for the AI / smart mode: common passwords with variants,
/// years, dates, keyboard walks and words derived from the target file name.
pub fn ai_prefix(file_stem: &str) -> Vec<String> {
    use std::collections::HashSet;
    let mut base = common_passwords();
    if !file_stem.is_empty() {
        base.push(file_stem.to_string());
        base.push(file_stem.to_ascii_lowercase());
    }
    let mut out = expand_variants(&base);
    for y in 1990..=2026 {
        out.push(y.to_string());
    }
    for d in [
        "0101", "1231", "0808", "520", "1314", "1314520", "5201314", "1314521",
    ] {
        out.push(d.to_string());
    }
    for k in [
        "qwertyuiop",
        "asdfghjkl",
        "zxcvbnm",
        "1qaz2wsx",
        "qazwsxedc",
        "qweasdzxc",
        "asdfzxcv",
        "1q2w3e4r",
        "q1w2e3r4",
        "zaq12wsx",
    ] {
        out.push(k.to_string());
    }
    let mut seen = HashSet::new();
    out.retain(|w| seen.insert(w.clone()));
    out
}
