//! Posts approved lines into Fahrenheit through its API.
//!
//!   expense  -> Checks (+ Check Split-outs)            money out of a bank/card account
//!   income   -> Receive Checks (+ Split-outs)          money in
//!   transfer -> Transfer Funds                         between two of your accounts
//!   journal  -> Manual Transaction (+ lines)           anything else, as a balanced entry
//!
//! Only the fields you would type in Fahrenheit are sent, so its autofill and
//! posting engine still run; each saved record is read back and checked.

use crate::error::{msg, Result};
use crate::fahrenheit::{t, Client, Record};
use crate::db;
use rusqlite::{params, Connection};
use serde::Serialize;

mod f {
    // Checks
    pub const CK_PAYEE_NAME: u32 = 175;
    pub const CK_AMOUNT: u32 = 176;
    pub const CK_BANK: u32 = 177;
    pub const CK_EXPENSE: u32 = 178;
    pub const CK_DATE: u32 = 179;
    pub const CK_CLASS: u32 = 360;
    pub const CK_NUMBER: u32 = 397;
    pub const CK_MEMO: u32 = 400;
    pub const CS_ACCOUNT: u32 = 188;
    pub const CS_AMOUNT: u32 = 189;
    pub const CS_CHECK: u32 = 190;
    // Receive Checks
    pub const RC_DATE: u32 = 288;
    pub const RC_PAYER_NAME: u32 = 290;
    pub const RC_AMOUNT: u32 = 291;
    pub const RC_DEPOSIT_TO: u32 = 292;
    pub const RC_INCOME: u32 = 293;
    pub const RC_NUMBER: u32 = 297;
    pub const RC_CLASS: u32 = 361;
    pub const RS_ACCOUNT: u32 = 294;
    pub const RS_AMOUNT: u32 = 295;
    pub const RS_CHECK: u32 = 296;
    // Transfer Funds
    pub const TF_DATE: u32 = 180;
    pub const TF_FROM: u32 = 181;
    pub const TF_TO: u32 = 182;
    pub const TF_AMOUNT: u32 = 183;
    pub const TF_MEMO: u32 = 196;
    // Manual Transactions
    pub const MT_DATE: u32 = 300;
    pub const MT_DESC: u32 = 306;
    pub const MT_CLASS: u32 = 362;
    pub const ML_TXN: u32 = 301;
    pub const ML_ACCOUNT: u32 = 302;
    pub const ML_CREDIT: u32 = 303;
    pub const ML_DEBIT: u32 = 305;
}

#[derive(Debug, Clone)]
pub struct Approved {
    pub id: i64,
    pub date: String,
    pub amount: f64,
    pub kind: String,
    pub payee: String,
    pub memo: String,
    pub reference: String,
    pub class_id: Option<i64>,
    pub bank_account: i64,
    pub splits: Vec<(i64, f64)>,
    pub allow_dup: bool,
}

fn money(v: f64) -> String {
    format!("{:.2}", v.abs())
}

pub fn load_approved(conn: &Connection) -> Result<Vec<Approved>> {
    let mut st = conn.prepare(
        "SELECT t.id, t.date, t.amount, t.kind, t.payee, t.memo, t.ref, t.class_id, p.account_id, t.allow_dup
         FROM txns t JOIN profiles p ON p.id=t.profile_id WHERE t.status='approved' ORDER BY t.date, t.id",
    )?;
    let rows: Vec<(Approved, Option<i64>)> = st
        .query_map([], |r| {
            Ok((
                Approved {
                    id: r.get(0)?,
                    date: r.get(1)?,
                    amount: r.get(2)?,
                    kind: r.get(3)?,
                    payee: r.get(4)?,
                    memo: r.get(5)?,
                    reference: r.get(6)?,
                    class_id: r.get(7)?,
                    bank_account: 0,
                    splits: vec![],
                    allow_dup: r.get::<_, i64>(9)? == 1,
                },
                r.get(8)?,
            ))
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut out = vec![];
    for (mut a, bank) in rows {
        a.bank_account = bank.unwrap_or(0);
        let mut st = conn.prepare("SELECT account_id, amount FROM splits WHERE txn_id=?1 ORDER BY amount DESC, id")?;
        a.splits = st
            .query_map([a.id], |r| Ok((r.get::<_, Option<i64>>(0)?.unwrap_or(0), r.get(1)?)))?
            .collect::<std::result::Result<_, _>>()?;
        out.push(a);
    }
    Ok(out)
}

/// Checks a line is complete and balanced before anything is sent.
pub fn validate(a: &Approved) -> Result<()> {
    if a.bank_account == 0 {
        return Err(msg("The bank profile has no Fahrenheit account; set it in Settings."));
    }
    if a.splits.is_empty() || a.splits.iter().any(|(acct, _)| *acct == 0) {
        return Err(msg("Every split needs an account."));
    }
    let total: f64 = a.splits.iter().map(|s| s.1).sum();
    if (total - a.amount.abs()).abs() > 0.005 {
        return Err(msg(format!("Splits total {total:.2} but the bank amount is {:.2}.", a.amount.abs())));
    }
    if a.kind == "transfer" && a.splits.len() != 1 {
        return Err(msg("A transfer goes to exactly one account."));
    }
    if a.splits.iter().any(|(acct, _)| *acct == a.bank_account) {
        return Err(msg("A split cannot use the bank account itself."));
    }
    Ok(())
}

fn opt(v: Option<i64>) -> String {
    v.map(|v| v.to_string()).unwrap_or_default()
}

fn create(c: &Client, table: u32, fields: Vec<(u32, String)>) -> Result<Record> {
    let fresh = c.new_record(table)?;
    let id = fresh.id().ok_or_else(|| msg(format!("Fahrenheit did not return an id for a new record in table {table}")))?;
    let fields: Vec<(u32, String)> = fields.into_iter().filter(|(_, v)| !v.is_empty()).collect();
    let saved = c.save(table, id, &fields)?;
    Ok(if saved.id().is_some() { saved } else { c.get_record(table, id)? })
}

fn verify(rec: &Record, field: u32, expected: f64) -> Result<()> {
    let got = rec.num(field);
    if (got - expected.abs()).abs() > 0.005 {
        return Err(msg(format!("Fahrenheit saved {got:.2} instead of {:.2}; please review it in Fahrenheit.", expected.abs())));
    }
    Ok(())
}

/// Looks for an existing Fahrenheit record with the same date and amount.
fn existing(c: &Client, a: &Approved) -> Result<Option<(u32, i64)>> {
    let amt = money(a.amount);
    let probes: &[(u32, u32, u32)] = match a.kind.as_str() {
        "expense" => &[(t::CHECKS, f::CK_DATE, f::CK_AMOUNT)],
        "income" => &[(t::RECV_CHECKS, f::RC_DATE, f::RC_AMOUNT)],
        "transfer" => &[(t::TRANSFERS, f::TF_DATE, f::TF_AMOUNT)],
        _ => &[],
    };
    for (table, fd, fa) in probes {
        if let Some(id) = c.search(*table, &[(*fd, a.date.as_str()), (*fa, amt.as_str())])?.first() {
            return Ok(Some((*table, *id)));
        }
    }
    Ok(None)
}

/// Posts one line; returns (table, record id).
pub fn post_one(c: &Client, a: &Approved) -> Result<(u32, i64)> {
    validate(a)?;
    if !a.allow_dup {
        if let Some((table, id)) = existing(c, a)? {
            return Err(msg(format!(
                "Possible duplicate: Fahrenheit already has a record (table {table} #{id}) on {} for {}. Tick 'Post anyway' if it is different.",
                a.date,
                money(a.amount)
            )));
        }
    }
    let bank = a.bank_account.to_string();
    let (first_acct, _) = a.splits[0];
    match a.kind.as_str() {
        "expense" => {
            let rec = create(
                c,
                t::CHECKS,
                vec![
                    (f::CK_DATE, a.date.clone()),
                    (f::CK_PAYEE_NAME, a.payee.clone()),
                    (f::CK_AMOUNT, money(a.amount)),
                    (f::CK_BANK, bank),
                    (f::CK_EXPENSE, first_acct.to_string()),
                    (f::CK_NUMBER, a.reference.clone()),
                    (f::CK_MEMO, a.memo.clone()),
                    (f::CK_CLASS, opt(a.class_id)),
                ],
            )?;
            let id = rec.id().unwrap_or_default();
            // Extra splits; the check's own expense account takes the remainder.
            for (acct, amt) in a.splits.iter().skip(1) {
                create(c, t::CHECK_SPLITS, vec![(f::CS_CHECK, id.to_string()), (f::CS_ACCOUNT, acct.to_string()), (f::CS_AMOUNT, money(*amt))])?;
            }
            verify(&c.get_record(t::CHECKS, id)?, f::CK_AMOUNT, a.amount)?;
            Ok((t::CHECKS, id))
        }
        "income" => {
            let rec = create(
                c,
                t::RECV_CHECKS,
                vec![
                    (f::RC_DATE, a.date.clone()),
                    (f::RC_PAYER_NAME, a.payee.clone()),
                    (f::RC_AMOUNT, money(a.amount)),
                    (f::RC_DEPOSIT_TO, bank),
                    (f::RC_INCOME, first_acct.to_string()),
                    (f::RC_NUMBER, a.reference.clone()),
                    (f::RC_CLASS, opt(a.class_id)),
                ],
            )?;
            let id = rec.id().unwrap_or_default();
            for (acct, amt) in a.splits.iter().skip(1) {
                create(c, t::RECV_SPLITS, vec![(f::RS_CHECK, id.to_string()), (f::RS_ACCOUNT, acct.to_string()), (f::RS_AMOUNT, money(*amt))])?;
            }
            verify(&c.get_record(t::RECV_CHECKS, id)?, f::RC_AMOUNT, a.amount)?;
            Ok((t::RECV_CHECKS, id))
        }
        "transfer" => {
            let (from, to) = if a.amount < 0.0 { (a.bank_account, first_acct) } else { (first_acct, a.bank_account) };
            let memo = if a.memo.is_empty() { a.payee.clone() } else { a.memo.clone() };
            let rec = create(
                c,
                t::TRANSFERS,
                vec![(f::TF_DATE, a.date.clone()), (f::TF_FROM, from.to_string()), (f::TF_TO, to.to_string()), (f::TF_AMOUNT, money(a.amount)), (f::TF_MEMO, memo)],
            )?;
            let id = rec.id().unwrap_or_default();
            verify(&c.get_record(t::TRANSFERS, id)?, f::TF_AMOUNT, a.amount)?;
            Ok((t::TRANSFERS, id))
        }
        "journal" => {
            let desc = if a.memo.is_empty() { a.payee.clone() } else { format!("{} - {}", a.payee, a.memo) };
            let rec = create(c, t::JOURNAL, vec![(f::MT_DATE, a.date.clone()), (f::MT_DESC, desc), (f::MT_CLASS, opt(a.class_id))])?;
            let id = rec.id().unwrap_or_default();
            // Money in debits the bank; money out credits it. Splits take the other side.
            let inflow = a.amount > 0.0;
            let mut lines = vec![(a.bank_account, a.amount.abs(), inflow)];
            lines.extend(a.splits.iter().map(|(acct, amt)| (*acct, *amt, !inflow)));
            for (acct, amt, debit) in lines {
                let (d, cr) = if debit { (money(amt), String::new()) } else { (String::new(), money(amt)) };
                create(c, t::JOURNAL_LI, vec![(f::ML_TXN, id.to_string()), (f::ML_ACCOUNT, acct.to_string()), (f::ML_DEBIT, d), (f::ML_CREDIT, cr)])?;
            }
            Ok((t::JOURNAL, id))
        }
        k => Err(msg(format!("Unknown kind '{k}'"))),
    }
}

#[derive(Serialize, Default)]
pub struct PostSummary {
    pub posted: usize,
    pub failed: usize,
    pub errors: Vec<(i64, String)>,
}

/// Posts every approved line. Failures stay in the Ready list with their error.
pub fn post_ready(conn: &Connection, c: &Client) -> Result<PostSummary> {
    let mut sum = PostSummary::default();
    for a in load_approved(conn)? {
        match post_one(c, &a) {
            Ok((table, id)) => {
                conn.execute(
                    "UPDATE txns SET status='posted', posted_table=?1, posted_id=?2, posted_at=?3, error='' WHERE id=?4",
                    params![table, id, db::now(), a.id],
                )?;
                sum.posted += 1;
            }
            Err(e) => {
                conn.execute("UPDATE txns SET error=?1 WHERE id=?2", params![e.to_string(), a.id])?;
                sum.errors.push((a.id, e.to_string()));
                sum.failed += 1;
            }
        }
    }
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(kind: &str, amount: f64, splits: Vec<(i64, f64)>) -> Approved {
        Approved {
            id: 1,
            date: "2026-12-01".into(),
            amount,
            kind: kind.into(),
            payee: "X".into(),
            memo: "".into(),
            reference: "".into(),
            class_id: None,
            bank_account: 131,
            splits,
            allow_dup: false,
        }
    }

    #[test]
    fn validation() {
        assert!(validate(&a("expense", -10.0, vec![(143, 10.0)])).is_ok());
        assert!(validate(&a("expense", -10.0, vec![(143, 6.0), (148, 4.0)])).is_ok());
        assert!(validate(&a("expense", -10.0, vec![(143, 6.0)])).is_err());
        assert!(validate(&a("expense", -10.0, vec![(0, 10.0)])).is_err());
        assert!(validate(&a("transfer", -10.0, vec![(139, 5.0), (140, 5.0)])).is_err());
        assert!(validate(&a("expense", -10.0, vec![(131, 10.0)])).is_err());
    }
}
