//! Turns raw bank descriptions into a readable payee and a matching key.
//!
//! "POS Purchase Non-PIN AMAZON.COM*3Y61K6W53 AMAZON.COM SEATTLE WA *****5853 12/11 14:34"
//!   -> payee "Amazon.com Amazon.com Seattle", key "AMAZON.COM AMAZON.COM SEATTLE"

use regex::Regex;
use std::sync::LazyLock;

static PREFIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(pos purchase (non-pin|with pin)|pos card transfer|pos purchase|pos debit|debit card purchase|checkcard|ach (debit|credit)|recurring payment|purchase authorized on \d\d/\d\d|preauthorized debit)\s*",
    )
    .unwrap()
});
/// Masked card number and everything after it (transaction date/time trailer).
static CARD_TAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[*xX#]{3,}\d{4}\b.*$").unwrap());
static US_STATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\s+(AL|AK|AZ|AR|CA|CO|CT|DE|DC|FL|GA|HI|ID|IL|IN|IA|KS|KY|LA|ME|MD|MA|MI|MN|MS|MO|MT|NE|NV|NH|NJ|NM|NY|NC|ND|OH|OK|OR|PA|RI|SC|SD|TN|TX|UT|VT|VA|WA|WV|WI|WY)$").unwrap()
});
/// Order/reference codes such as "*3Y61K6W53" or "#12345".
static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[*#][A-Z0-9]*\d[A-Z0-9]*").unwrap());
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+").unwrap());
static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d{4,}").unwrap());

pub struct Payee {
    pub name: String,
    pub key: String,
}

pub fn normalize(raw: &str) -> Payee {
    let mut s = PREFIX.replace(raw, "").to_string();
    s = CARD_TAIL.replace(&s, "").to_string();
    s = s.to_uppercase();
    s = CODE.replace_all(&s, " ").to_string();
    s = s.replace('*', " ");
    s = SPACES.replace_all(s.trim(), " ").to_string();
    let stripped = US_STATE.replace(&s, "").to_string();
    let key = if stripped.is_empty() { s } else { stripped };
    Payee { name: title_case(&key), key }
}

/// Digits of 4+ length inside a description (e.g. "Internet Transfer to 1092071").
pub fn account_numbers(raw: &str) -> Vec<String> {
    DIGITS.find_iter(raw).map(|m| m.as_str().to_string()).collect()
}

pub fn looks_like_transfer(raw: &str) -> bool {
    let u = raw.to_uppercase();
    u.contains("TRANSFER") && !u.contains("POS CARD TRANSFER") || u.contains("XFER")
}

fn title_case(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            // Keep one/two-letter tokens ("US", "D", "E") as written.
            if w.len() <= 2 {
                return w.to_string();
            }
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Similarity of two payee keys: number of leading tokens that agree, where a
/// token agrees if equal or one is a truncation (>= 3 chars) of the other.
/// Bank descriptions truncate merchant names differently from month to month
/// ("D E RICHARD GAR" vs "D E RICHARD GARAGE").
pub fn prefix_score(a: &str, b: &str) -> usize {
    a.split(' ')
        .zip(b.split(' '))
        .take_while(|(x, y)| x == y || (x.len() >= 3 && y.len() >= 3 && (x.starts_with(*y) || y.starts_with(*x))))
        .count()
}

/// Returns a 0..1 match quality, or None if the keys are not the same merchant.
pub fn match_quality(rule_key: &str, key: &str) -> Option<f64> {
    if rule_key == key {
        return Some(1.0);
    }
    let rule_len = rule_key.split(' ').count();
    let n = prefix_score(rule_key, key);
    let needed = rule_len.min(2).max(1);
    // Single short token keys ("US") are too weak to match on their own.
    if n < needed || (n == 1 && rule_key.split(' ').next().map_or(0, str::len) < 4) {
        return None;
    }
    Some((n as f64 / rule_len.max(1) as f64).min(1.0) * 0.9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enb_descriptions() {
        let p = normalize("POS Purchase Non-PIN AMAZON.COM*3Y61K6W53 AMAZON.COM SEATTLE WA *****5853 12/11 14:34");
        assert_eq!(p.key, "AMAZON.COM AMAZON.COM SEATTLE");
        let p = normalize("POS Purchase Non-PIN US MOBILE NEW YORK NY *****5853 12/11 05:07");
        assert_eq!(p.key, "US MOBILE NEW YORK");
        assert_eq!(p.name, "US Mobile New York");
        let p = normalize("POS Purchase Non-PIN PAYPAL *PIRATE SHIP P JACKSON WY *****5853 11/25 13:26");
        assert_eq!(p.key, "PAYPAL PIRATE SHIP P JACKSON");
        let p = normalize("POS CARD TRANSFER ADOBE INC ADOBE ADOBE.COM SAN JOSE CA *****5853 11/15 20:15");
        assert_eq!(p.key, "ADOBE INC ADOBE ADOBE.COM SAN JOSE");
        let p = normalize("Internet Transfer to 1092071");
        assert_eq!(p.key, "INTERNET TRANSFER TO 1092071");
    }

    #[test]
    fn truncated_names_match() {
        let a = normalize("POS Purchase With PIN D E RICHARD GAR FREDERICKSBU PA *****5853 12/10 17:43").key;
        let b = normalize("POS Purchase With PIN D E RICHARD GARAGE FREDERICKSBUR PA *****5853 11/20 20:07").key;
        assert!(match_quality(&a, &b).unwrap() > 0.8);
        assert!(match_quality("AMAZON.COM AMAZON.COM SEATTLE", "STAR GAS & DIES BETHEL").is_none());
        assert!(match_quality("US MOBILE NEW YORK", "US BANK").is_none());
    }

    #[test]
    fn transfers() {
        assert!(looks_like_transfer("Internet Transfer to 1092071"));
        assert!(!looks_like_transfer("POS CARD TRANSFER ADOBE INC"));
        assert_eq!(account_numbers("Internet Transfer to 1092071"), vec!["1092071"]);
    }
}
