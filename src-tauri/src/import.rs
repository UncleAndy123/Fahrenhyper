//! Bank CSV parsing, de-duplication, import bookkeeping and date-range coverage.

use crate::error::{msg, Result};
use crate::{db, guess, payee};
use chrono::NaiveDate;
use rusqlite::{params, Connection};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub date: NaiveDate,
    pub amount: f64,
    pub desc: String,
    pub reference: String,
    pub memo: String,
    pub category: String,
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub rows: Vec<Row>,
    /// End-of-day balances reported by the bank.
    pub balances: Vec<(NaiveDate, f64)>,
    /// Last four digits of a masked card number seen in descriptions, if any.
    pub card_hint: Option<String>,
}

#[derive(Default)]
struct Columns {
    date: Option<usize>,
    desc: Option<usize>,
    amount: Option<usize>,
    debit: Option<usize>,
    credit: Option<usize>,
    balance: Option<usize>,
    reference: Option<usize>,
    memo: Option<usize>,
    category: Option<usize>,
}

fn detect(headers: &csv::StringRecord) -> Result<Columns> {
    let mut c = Columns::default();
    for (i, h) in headers.iter().enumerate() {
        let h = h.trim().trim_start_matches('\u{feff}').to_lowercase();
        let slot = match h.as_str() {
            "date" | "posting date" | "post date" | "posted date" | "transaction date" | "trans date" | "trans. date" => &mut c.date,
            "description" | "payee" | "name" | "details" | "transaction description" => &mut c.desc,
            "amount" | "transaction amount" => &mut c.amount,
            "debit" | "debits" | "withdrawal" | "withdrawals" | "withdrawal amount" => &mut c.debit,
            "credit" | "credits" | "deposit" | "deposits" | "deposit amount" => &mut c.credit,
            "balance" | "running balance" | "running bal." => &mut c.balance,
            "ref/check" | "check" | "check number" | "check #" | "ref" | "reference" | "reference number" => &mut c.reference,
            "memo" | "notes" => &mut c.memo,
            "category" => &mut c.category,
            _ => continue,
        };
        slot.get_or_insert(i);
    }
    if c.date.is_none() || c.desc.is_none() || (c.amount.is_none() && c.debit.is_none() && c.credit.is_none()) {
        return Err(msg("Unrecognised CSV: need Date, Description and Amount (or Debit/Credit) columns."));
    }
    Ok(c)
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    for f in ["%m/%d/%Y", "%Y-%m-%d", "%m/%d/%y", "%m-%d-%Y", "%Y/%m/%d"] {
        if let Ok(d) = NaiveDate::parse_from_str(s, f) {
            return Some(d);
        }
    }
    None
}

fn parse_amount(s: &str) -> Option<f64> {
    let t = s.trim();
    if t.is_empty() {
        return None;
    }
    let neg = (t.starts_with('(') && t.ends_with(')')) || t.starts_with('-') || t.ends_with('-');
    let clean: String = t.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
    let v: f64 = clean.parse().ok()?;
    Some(if neg { -v } else { v })
}

pub fn parse(bytes: &[u8]) -> Result<Parsed> {
    let text = String::from_utf8_lossy(bytes);
    let mut rdr = csv::ReaderBuilder::new().flexible(true).trim(csv::Trim::All).from_reader(text.as_bytes());
    let cols = detect(rdr.headers()?)?;
    let card = regex::Regex::new(r"\*{3,}(\d{4})").unwrap();
    let mut out = Parsed::default();
    let get = |r: &csv::StringRecord, i: Option<usize>| i.and_then(|i| r.get(i)).unwrap_or("").to_string();
    for rec in rdr.records() {
        let rec = rec?;
        let Some(date) = parse_date(&get(&rec, cols.date)) else { continue };
        let desc = get(&rec, cols.desc);
        let amount = match cols.amount.and_then(|i| rec.get(i)).and_then(parse_amount) {
            Some(a) => Some(a),
            None => {
                let d = cols.debit.and_then(|i| rec.get(i)).and_then(parse_amount).map(|v| -v.abs());
                let c = cols.credit.and_then(|i| rec.get(i)).and_then(parse_amount).map(f64::abs);
                d.or(c)
            }
        };
        let balance = cols.balance.and_then(|i| rec.get(i)).and_then(parse_amount);
        match amount {
            // ENB reports end-of-day balances as rows without an amount.
            None => {
                if let Some(b) = balance {
                    if desc.to_lowercase().contains("bal") && !out.balances.iter().any(|(d, _)| *d == date) {
                        out.balances.push((date, b));
                    }
                }
            }
            Some(amount) if amount != 0.0 => {
                if out.card_hint.is_none() {
                    out.card_hint = card.captures(&desc).map(|c| c[1].to_string());
                }
                out.rows.push(Row {
                    date,
                    amount: (amount * 100.0).round() / 100.0,
                    desc,
                    reference: get(&rec, cols.reference),
                    memo: get(&rec, cols.memo),
                    category: get(&rec, cols.category),
                })
            }
            _ => {}
        }
    }
    if out.rows.is_empty() && out.balances.is_empty() {
        return Err(msg("No transactions found in this file."));
    }
    Ok(out)
}

/// FNV-1a 64-bit: stable across builds and platforms (unlike std's hasher).
fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Stable identity of a bank line. Identical lines on the same day are told apart by
/// their occurrence number, so overlapping downloads de-duplicate exactly.
pub fn fingerprints(profile_id: i64, rows: &[Row]) -> Vec<String> {
    let mut seen = std::collections::HashMap::<String, usize>::new();
    rows.iter()
        .map(|r| {
            let base = format!("{profile_id}|{}|{:.2}|{}", r.date, r.amount, r.desc.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase());
            let n = seen.entry(base.clone()).or_insert(0);
            *n += 1;
            fnv(&format!("{base}|{n}"))
        })
        .collect()
}

#[derive(Serialize)]
pub struct ImportResult {
    pub import_id: i64,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub rows_total: usize,
    pub rows_new: usize,
    pub rows_dup: usize,
    pub warnings: Vec<String>,
}

pub fn import(conn: &mut Connection, profile_id: i64, file_name: &str, bytes: &[u8]) -> Result<ImportResult> {
    let p = parse(bytes)?;
    let invert: bool = conn.query_row("SELECT invert_sign FROM profiles WHERE id=?1", [profile_id], |r| r.get(0))?;
    let rows: Vec<Row> = p
        .rows
        .into_iter()
        .map(|mut r| {
            if invert {
                r.amount = -r.amount
            }
            r
        })
        .collect();
    let fps = fingerprints(profile_id, &rows);
    let (from, to) = (
        rows.iter().map(|r| r.date).chain(p.balances.iter().map(|b| b.0)).min().map(|d| d.to_string()),
        rows.iter().map(|r| r.date).chain(p.balances.iter().map(|b| b.0)).max().map(|d| d.to_string()),
    );

    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO imports(profile_id, file_name, imported_at, date_from, date_to, rows_total, rows_new, rows_dup) VALUES (?1,?2,?3,?4,?5,?6,0,0)",
        params![profile_id, file_name, db::now(), from, to, rows.len()],
    )?;
    let import_id = tx.last_insert_rowid();
    if let Some(hint) = &p.card_hint {
        tx.execute("UPDATE profiles SET card_hint=?1 WHERE id=?2 AND card_hint=''", params![hint, profile_id])?;
    }
    for (d, b) in &p.balances {
        tx.execute(
            "INSERT INTO bank_balances(profile_id, date, balance) VALUES (?1,?2,?3) ON CONFLICT DO UPDATE SET balance=excluded.balance",
            params![profile_id, d.to_string(), b],
        )?;
    }
    let mut new_ids = vec![];
    for (r, fp) in rows.iter().zip(&fps) {
        let pay = payee::normalize(&r.desc);
        let n = tx.execute(
            "INSERT OR IGNORE INTO txns(profile_id, import_id, fingerprint, date, amount, raw_desc, ref, bank_category, payee, payee_key, memo, kind)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                profile_id, import_id, fp, r.date.to_string(), r.amount, r.desc, r.reference, r.category, pay.name, pay.key, r.memo,
                if r.amount < 0.0 { "expense" } else { "income" }
            ],
        )?;
        if n == 1 {
            new_ids.push(tx.last_insert_rowid());
        }
    }
    let dup = rows.len() - new_ids.len();
    tx.execute("UPDATE imports SET rows_new=?1, rows_dup=?2 WHERE id=?3", params![new_ids.len(), dup, import_id])?;
    for id in &new_ids {
        guess::apply(&tx, *id)?;
    }
    guess::match_transfers(&tx)?;
    tx.commit()?;

    let warnings = continuity(conn, profile_id)?
        .into_iter()
        .filter(|g| g.mismatch.abs() >= 0.005)
        .map(|g| format!("Between {} and {} the bank balance moved {:.2} but imported lines total {:.2}: transactions may be missing.", g.from, g.to, g.bank_change, g.bank_change - g.mismatch))
        .collect();
    Ok(ImportResult { import_id, date_from: from, date_to: to, rows_total: rows.len(), rows_new: new_ids.len(), rows_dup: dup, warnings })
}

#[derive(Serialize, Debug)]
pub struct Gap {
    pub from: String,
    pub to: String,
    pub bank_change: f64,
    /// bank_change minus the sum of imported lines in (from, to]; 0 means complete.
    pub mismatch: f64,
}

/// Compares consecutive bank-reported balances with the imported lines between them.
pub fn continuity(conn: &Connection, profile_id: i64) -> Result<Vec<Gap>> {
    let mut st = conn.prepare("SELECT date, balance FROM bank_balances WHERE profile_id=?1 ORDER BY date")?;
    let bals: Vec<(String, f64)> = st.query_map([profile_id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
    let mut out = vec![];
    for w in bals.windows(2) {
        let sum: f64 = conn.query_row(
            "SELECT COALESCE(SUM(amount),0) FROM txns WHERE profile_id=?1 AND date>?2 AND date<=?3",
            params![profile_id, w[0].0, w[1].0],
            |r| r.get(0),
        )?;
        let change = w[1].1 - w[0].1;
        out.push(Gap { from: w[0].0.clone(), to: w[1].0.clone(), bank_change: round2(change), mismatch: round2(change - sum) });
    }
    Ok(out)
}

#[derive(Serialize)]
pub struct Coverage {
    pub profile_id: i64,
    pub profile: String,
    /// Merged date ranges covered by imported files.
    pub ranges: Vec<(String, String)>,
    pub last_date: Option<String>,
    pub last_import: Option<String>,
    pub latest_balance: Option<(String, f64)>,
    pub gaps: Vec<Gap>,
    pub suggest_from: Option<String>,
}

pub fn coverage(conn: &Connection) -> Result<Vec<Coverage>> {
    let mut st = conn.prepare("SELECT id, name FROM profiles ORDER BY name")?;
    let profiles: Vec<(i64, String)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
    let mut out = vec![];
    for (id, name) in profiles {
        let mut st = conn.prepare("SELECT date_from, date_to FROM imports WHERE profile_id=?1 AND date_from IS NOT NULL ORDER BY date_from")?;
        let raw: Vec<(String, String)> = st.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
        let ranges = merge_ranges(raw);
        let last_import: Option<String> = conn.query_row("SELECT MAX(imported_at) FROM imports WHERE profile_id=?1", [id], |r| r.get(0))?;
        let latest_balance = conn
            .query_row("SELECT date, balance FROM bank_balances WHERE profile_id=?1 ORDER BY date DESC LIMIT 1", [id], |r| Ok((r.get(0)?, r.get(1)?)))
            .ok();
        let last_date = ranges.last().map(|r| r.1.clone());
        let gaps = continuity(conn, id)?.into_iter().filter(|g| g.mismatch.abs() >= 0.005).collect();
        out.push(Coverage { profile_id: id, profile: name, suggest_from: last_date.clone(), ranges, last_date, last_import, latest_balance, gaps });
    }
    Ok(out)
}

/// Merges overlapping or touching (next-day) ranges of ISO dates.
pub fn merge_ranges(mut v: Vec<(String, String)>) -> Vec<(String, String)> {
    v.sort();
    let mut out: Vec<(String, String)> = vec![];
    for (a, b) in v {
        if let Some(last) = out.last_mut() {
            let next = NaiveDate::parse_from_str(&last.1, "%Y-%m-%d").ok().and_then(|d| d.succ_opt()).map(|d| d.to_string());
            if a <= last.1 || Some(&a) == next.as_ref() {
                if b > last.1 {
                    last.1 = b;
                }
                continue;
            }
        }
        out.push((a, b));
    }
    out
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENB: &str = include_str!("../../tests/fixtures/enb_sample.csv");

    fn setup() -> Connection {
        let c = db::memory();
        c.execute("INSERT INTO profiles(id, name, account_id) VALUES (1, 'Checking', 131)", []).unwrap();
        c
    }

    #[test]
    fn parses_enb_format() {
        let p = parse(ENB.as_bytes()).unwrap();
        assert_eq!(p.rows.len(), 8);
        assert_eq!(p.balances.len(), 6);
        assert_eq!(p.card_hint.as_deref(), Some("1234"));
        assert_eq!(p.rows[0].amount, -18.74);
        assert_eq!(p.rows[0].date, NaiveDate::from_ymd_opt(2026, 12, 14).unwrap());
    }

    #[test]
    fn debit_credit_columns() {
        let csv = "Posting Date,Description,Debit,Credit\n2026-01-02,Coffee,4.50,\n2026-01-03,Paycheck,,1000.00\n";
        let p = parse(csv.as_bytes()).unwrap();
        assert_eq!(p.rows[0].amount, -4.5);
        assert_eq!(p.rows[1].amount, 1000.0);
    }

    #[test]
    fn reimport_is_idempotent_and_tracks_range() {
        let mut c = setup();
        let a = import(&mut c, 1, "a.csv", ENB.as_bytes()).unwrap();
        assert_eq!((a.rows_new, a.rows_dup), (8, 0));
        assert_eq!(a.date_from.as_deref(), Some("2026-11-30"));
        assert_eq!(a.date_to.as_deref(), Some("2026-12-14"));
        assert!(a.warnings.is_empty(), "{:?}", a.warnings);
        let b = import(&mut c, 1, "b.csv", ENB.as_bytes()).unwrap();
        assert_eq!((b.rows_new, b.rows_dup), (0, 8));
        let cov = coverage(&c).unwrap();
        assert_eq!(cov[0].ranges, vec![("2026-11-30".into(), "2026-12-14".into())]);
    }

    #[test]
    fn identical_same_day_lines_are_both_kept() {
        let rows = vec![
            Row { date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(), amount: -3.0, desc: "X".into(), reference: "".into(), memo: "".into(), category: "".into() };
            2
        ];
        let f = fingerprints(1, &rows);
        assert_ne!(f[0], f[1]);
    }

    #[test]
    fn detects_missing_lines() {
        let mut c = setup();
        let partial: String = ENB.lines().filter(|l| !l.contains("-46.68")).collect::<Vec<_>>().join("\n");
        let r = import(&mut c, 1, "p.csv", partial.as_bytes()).unwrap();
        assert_eq!(r.warnings.len(), 1);
    }

    #[test]
    fn merges_ranges() {
        let m = merge_ranges(vec![("2026-01-01".into(), "2026-01-31".into()), ("2026-02-01".into(), "2026-02-10".into()), ("2026-03-01".into(), "2026-03-05".into())]);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].1, "2026-02-10");
    }
}
