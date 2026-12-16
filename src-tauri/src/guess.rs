//! Guesses the Fahrenheit account, kind and payee for imported bank lines, and
//! learns from every approval. Order of evidence:
//!   1. your explicit rules (contains / regex / payee)     confidence 0.95
//!   2. transfer detection by account number in the text   0.85
//!   3. learned payee rules (fuzzy merchant match)         up to 0.9
//!   4. the bank's own category, as previously mapped      0.35
//! Lines you edited by hand are never re-guessed.

use crate::error::Result;
use crate::{db, payee};
use rusqlite::{params, Connection, OptionalExtension};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Guess {
    pub kind: String,
    pub account_id: Option<i64>,
    pub payee_name: Option<String>,
    pub class_id: Option<i64>,
    pub source: String,
    pub confidence: f64,
}

struct Line {
    amount: f64,
    raw: String,
    key: String,
    category: String,
}

struct Rule {
    id: i64,
    matcher: String,
    pattern: String,
    account_id: Option<i64>,
    kind: Option<String>,
    payee_name: String,
    class_id: Option<i64>,
    learned: bool,
    hits: i64,
}

fn sign_kind(amount: f64) -> String {
    if amount < 0.0 { "expense" } else { "income" }.into()
}

/// Learned kinds of expense/income follow the sign, so a refund from a usual
/// expense payee becomes income credited to the same expense account.
fn resolve_kind(rule_kind: Option<&str>, amount: f64) -> String {
    match rule_kind {
        Some("transfer") => "transfer".into(),
        Some("journal") => "journal".into(),
        _ => sign_kind(amount),
    }
}

fn rules(conn: &Connection) -> Result<Vec<Rule>> {
    let mut st = conn.prepare(
        "SELECT id, match, pattern, account_id, kind, payee_name, class_id, learned, hits FROM rules ORDER BY learned, priority DESC, hits DESC, id",
    )?;
    let v = st
        .query_map([], |r| {
            Ok(Rule {
                id: r.get(0)?,
                matcher: r.get(1)?,
                pattern: r.get(2)?,
                account_id: r.get(3)?,
                kind: r.get(4)?,
                payee_name: r.get(5)?,
                class_id: r.get(6)?,
                learned: r.get::<_, i64>(7)? == 1,
                hits: r.get(8)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

fn from_rule(r: &Rule, amount: f64, source: String, confidence: f64) -> Guess {
    Guess {
        kind: resolve_kind(r.kind.as_deref(), amount),
        account_id: r.account_id,
        payee_name: (!r.payee_name.is_empty()).then(|| r.payee_name.clone()),
        class_id: r.class_id,
        source,
        confidence,
    }
}

fn guess_line(conn: &Connection, l: &Line) -> Result<Guess> {
    let all = rules(conn)?;
    let upper = l.raw.to_uppercase();

    // 1. Explicit rules, in priority order.
    for r in all.iter().filter(|r| !r.learned) {
        let hit = match r.matcher.as_str() {
            "contains" => upper.contains(&r.pattern.to_uppercase()),
            "regex" => regex::RegexBuilder::new(&r.pattern).case_insensitive(true).build().map(|re| re.is_match(&l.raw)).unwrap_or(false),
            _ => payee::match_quality(&r.pattern, &l.key).is_some(),
        };
        if hit {
            return Ok(from_rule(r, l.amount, format!("Rule #{}: {} \"{}\"", r.id, r.matcher, r.pattern), 0.95));
        }
    }

    // 2. Transfers between your own accounts, matched by account number.
    if payee::looks_like_transfer(&l.raw) {
        let mut target = None;
        for n in payee::account_numbers(&l.raw) {
            target = conn
                .query_row(
                    "SELECT id FROM accounts WHERE inst_number<>'' AND (inst_number=?1 OR ?1 LIKE '%'||inst_number OR inst_number LIKE '%'||?1)",
                    [&n],
                    |r| r.get(0),
                )
                .optional()?;
            if target.is_some() {
                break;
            }
        }
        if target.is_none() {
            // Fall back to what a learned rule says about this exact text.
            if let Some(r) = all.iter().find(|r| r.learned && r.pattern == l.key && r.kind.as_deref() == Some("transfer")) {
                return Ok(from_rule(r, l.amount, "Learned transfer".into(), 0.9));
            }
        }
        return Ok(Guess {
            kind: "transfer".into(),
            account_id: target,
            source: if target.is_some() { "Transfer: account number matched".into() } else { "Looks like a transfer".into() },
            confidence: if target.is_some() { 0.85 } else { 0.3 },
            ..Default::default()
        });
    }

    // 3. Learned payees (fuzzy merchant match), best quality then most used.
    let best = all
        .iter()
        .filter(|r| r.learned && r.matcher == "payee")
        .filter_map(|r| payee::match_quality(&r.pattern, &l.key).map(|q| (q, r)))
        .max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.hits.cmp(&b.1.hits)));
    if let Some((q, r)) = best {
        let conf = q * (0.6 + 0.4 * (r.hits.min(4) as f64) / 4.0);
        let label = if q >= 1.0 { "Learned payee" } else { "Similar payee" };
        return Ok(from_rule(r, l.amount, format!("{label} ({} approvals)", r.hits), conf));
    }

    // 4. Bank category previously mapped to an account.
    if !l.category.is_empty() {
        if let Some(acct) = conn
            .query_row(
                "SELECT account_id FROM category_map WHERE bank_category=?1 ORDER BY hits DESC LIMIT 1",
                [&l.category],
                |r| r.get::<_, i64>(0),
            )
            .optional()?
        {
            return Ok(Guess { kind: sign_kind(l.amount), account_id: Some(acct), source: format!("Bank category \"{}\"", l.category), confidence: 0.35, ..Default::default() });
        }
    }

    Ok(Guess { kind: sign_kind(l.amount), source: "No match yet".into(), ..Default::default() })
}

fn load(conn: &Connection, id: i64) -> Result<Line> {
    Ok(conn.query_row(
        "SELECT amount, raw_desc, payee_key, bank_category FROM txns WHERE id=?1",
        [id],
        |r| Ok(Line { amount: r.get(0)?, raw: r.get(1)?, key: r.get(2)?, category: r.get(3)? }),
    )?)
}

/// Re-guesses one pending line and replaces its splits with a single full-amount split.
pub fn apply(conn: &Connection, id: i64) -> Result<()> {
    let l = load(conn, id)?;
    let g = guess_line(conn, &l)?;
    conn.execute(
        "UPDATE txns SET kind=?1, payee=COALESCE(?2, payee), class_id=COALESCE(?3, class_id), guess_source=?4, confidence=?5 WHERE id=?6",
        params![g.kind, g.payee_name, g.class_id, g.source, g.confidence, id],
    )?;
    conn.execute("DELETE FROM splits WHERE txn_id=?1", [id])?;
    conn.execute("INSERT INTO splits(txn_id, account_id, amount) VALUES (?1, ?2, ?3)", params![id, g.account_id, l.amount.abs()])?;
    Ok(())
}

/// Re-guesses every pending line that was not edited by hand.
pub fn reguess_pending(conn: &Connection) -> Result<usize> {
    let mut st = conn.prepare("SELECT id FROM txns WHERE status='pending' AND guess_source<>'manual'")?;
    let ids: Vec<i64> = st.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
    for id in &ids {
        apply(conn, *id)?;
    }
    match_transfers(conn)?;
    Ok(ids.len())
}

/// Records what the user approved so the next similar line is guessed the same way.
pub fn learn(conn: &Connection, id: i64) -> Result<()> {
    let (key, kind, payee, class_id, category): (String, String, String, Option<i64>, String) = conn.query_row(
        "SELECT payee_key, kind, payee, class_id, bank_category FROM txns WHERE id=?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
    )?;
    let accounts: Vec<i64> = {
        let mut st = conn.prepare("SELECT account_id FROM splits WHERE txn_id=?1 AND account_id IS NOT NULL ORDER BY amount DESC")?;
        let v = st.query_map([id], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
        v
    };
    let Some(&account) = accounts.first() else { return Ok(()) };
    if key.is_empty() {
        return Ok(());
    }
    let stored_kind = if kind == "transfer" || kind == "journal" { Some(kind) } else { None };
    conn.execute(
        "INSERT INTO rules(match, pattern, account_id, kind, payee_name, class_id, learned, hits, updated_at)
         VALUES ('payee', ?1, ?2, ?3, ?4, ?5, 1, 1, ?6)
         ON CONFLICT(match, pattern) DO UPDATE SET
           hits = CASE WHEN rules.account_id IS excluded.account_id THEN rules.hits + 1 ELSE 1 END,
           account_id = excluded.account_id, kind = excluded.kind, payee_name = excluded.payee_name,
           class_id = excluded.class_id, updated_at = excluded.updated_at
         WHERE rules.learned = 1",
        params![key, account, stored_kind, payee, class_id, db::now()],
    )?;
    if !category.is_empty() {
        conn.execute(
            "INSERT INTO category_map(bank_category, account_id, hits) VALUES (?1, ?2, 1)
             ON CONFLICT DO UPDATE SET hits = hits + 1",
            params![category, account],
        )?;
    }
    Ok(())
}

/// When a transfer between two imported accounts appears in both CSVs, keep one
/// side and set the mirror line aside so it is not posted twice.
pub fn match_transfers(conn: &Connection) -> Result<()> {
    conn.execute(
        "UPDATE txns AS o SET status='ignored', note='Other side of transfer #' || t.id
         FROM txns t JOIN splits s ON s.txn_id = t.id JOIN profiles p ON p.account_id = s.account_id
         WHERE t.kind='transfer' AND t.status IN ('pending','approved','posted')
           AND o.profile_id = p.id AND o.status='pending' AND o.id <> t.id
           AND ROUND(o.amount + t.amount, 2) = 0
           AND ABS(julianday(o.date) - julianday(t.date)) <= 5
           AND o.id > t.id",
        [],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::import;

    const ENB: &str = include_str!("../../tests/fixtures/enb_sample.csv");

    fn setup() -> Connection {
        let c = db::memory();
        c.execute_batch(
            "INSERT INTO accounts(id, number, name, kind, parent, inst_number) VALUES
               (131,'11010','Checking','Assets',2,'5550123'), (139,'11200','Savings','Assets',2,'9990001'),
               (143,'50125','Fuel','Expenses',13,''), (161,'50200','Phone','Expenses',13,''), (148,'50070','Shopping','Expenses',13,'');
             INSERT INTO profiles(id, name, account_id) VALUES (1,'Checking',131), (2,'Savings',139);",
        )
        .unwrap();
        c
    }

    fn txn(c: &Connection, needle: &str) -> (i64, String, Option<i64>, f64) {
        c.query_row(
            "SELECT t.id, t.kind, s.account_id, t.confidence FROM txns t JOIN splits s ON s.txn_id=t.id WHERE t.raw_desc LIKE ?1 ORDER BY t.id LIMIT 1",
            [format!("%{needle}%")],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
    }

    #[test]
    fn transfer_found_by_account_number() {
        let mut c = setup();
        import::import(&mut c, 1, "a.csv", ENB.as_bytes()).unwrap();
        let (_, kind, acct, conf) = txn(&c, "Transfer to 9990001");
        assert_eq!((kind.as_str(), acct), ("transfer", Some(139)));
        assert!(conf >= 0.85);
    }

    #[test]
    fn learns_from_approval_and_reguesses() {
        let mut c = setup();
        import::import(&mut c, 1, "a.csv", ENB.as_bytes()).unwrap();
        let (id, _, acct, _) = txn(&c, "FUEL STOP");
        assert_eq!(acct, None);
        c.execute("UPDATE splits SET account_id=143 WHERE txn_id=?1", [id]).unwrap();
        c.execute("UPDATE txns SET status='approved', guess_source='manual' WHERE id=?1", [id]).unwrap();
        learn(&c, id).unwrap();
        reguess_pending(&c).unwrap();
        let other: (Option<i64>, f64) = c
            .query_row(
                "SELECT s.account_id, t.confidence FROM txns t JOIN splits s ON s.txn_id=t.id WHERE t.raw_desc LIKE '%FUEL STOP%' AND t.id<>?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(other.0, Some(143));
        assert!(other.1 > 0.5);
    }

    #[test]
    fn explicit_rule_wins() {
        let mut c = setup();
        c.execute(
            "INSERT INTO rules(match, pattern, account_id, learned, updated_at) VALUES ('contains','EXAMPLE PHONE',161,0,'')",
            [],
        )
        .unwrap();
        import::import(&mut c, 1, "a.csv", ENB.as_bytes()).unwrap();
        let (_, kind, acct, conf) = txn(&c, "EXAMPLE PHONE");
        assert_eq!((kind.as_str(), acct, conf), ("expense", Some(161), 0.95));
    }

    #[test]
    fn mirror_side_of_transfer_is_set_aside() {
        let mut c = setup();
        import::import(&mut c, 1, "a.csv", ENB.as_bytes()).unwrap();
        let sav = "Date,Description,Amount\n12/15/2026,Internet Transfer from 5550123,100\n";
        import::import(&mut c, 2, "s.csv", sav.as_bytes()).unwrap();
        let st: String = c.query_row("SELECT status FROM txns WHERE profile_id=2", [], |r| r.get(0)).unwrap();
        assert_eq!(st, "ignored");
    }
}
