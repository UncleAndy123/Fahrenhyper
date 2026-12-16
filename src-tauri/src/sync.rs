//! Mirrors Fahrenheit's chart of accounts and money movements into the local
//! ledger table as balanced double-entry lines (debit > 0, credit < 0).

use crate::error::Result;
use crate::fahrenheit::{rel, t, Client, Record};
use rusqlite::{params, Connection};
use serde::Serialize;

mod f {
    pub const ACC_NAME: u32 = 54;
    pub const ACC_TYPE: u32 = 55;
    pub const ACC_PARENT: u32 = 56;
    pub const ACC_NUMBER: u32 = 57;
    pub const ACC_INST_NUMBER: u32 = 545;
}

#[derive(Serialize, Default)]
pub struct SyncSummary {
    pub accounts: usize,
    pub records: usize,
    pub lines: usize,
    pub removed: usize,
    pub skipped: Vec<String>,
}

pub fn sync_accounts(conn: &mut Connection, c: &Client) -> Result<usize> {
    let ids = c.search(t::CHART, &[])?;
    let mut rows = vec![];
    for id in &ids {
        let r = c.get_record(t::CHART, *id)?;
        rows.push((*id, r.str(f::ACC_NUMBER).to_string(), r.str(f::ACC_NAME).to_string(), r.str(f::ACC_TYPE).to_string(), r.int(f::ACC_PARENT).unwrap_or(-1), r.str(f::ACC_INST_NUMBER).to_string()));
    }
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM accounts", [])?;
    for (id, num, name, kind, parent, inst) in &rows {
        tx.execute(
            "INSERT INTO accounts(id, number, name, kind, parent, inst_number) VALUES (?1,?2,?3,?4,?5,?6)",
            params![id, num, name, kind, parent, inst],
        )?;
    }
    tx.commit()?;
    let classes: Vec<(i64, String)> =
        c.search(t::CLASSES, &[])?.into_iter().map(|id| c.get_record(t::CLASSES, id).map(|r| (id, r.str(354).to_string()))).collect::<Result<_>>()?;
    conn.execute("DELETE FROM classes", [])?;
    for (id, name) in classes {
        conn.execute("INSERT INTO classes(id, name) VALUES (?1, ?2)", params![id, name])?;
    }
    Ok(rows.len())
}

/// A ledger line before storage: (account, amount, payee, memo).
type Line = (i64, f64, String, String);

/// Pulls the split/line records of a header through its relationship.
fn children(c: &Client, table: u32, id: i64, relationship: u32, child_table: u32) -> Result<Vec<Record>> {
    c.related(table, id, relationship)?.into_iter().map(|cid| c.get_record(child_table, cid)).collect()
}

/// Date and balanced lines for one money-moving record.
fn lines_for(c: &Client, table: u32, id: i64, r: &Record, undeposited: i64) -> Result<(String, Vec<Line>)> {
    let s = |f: u32| r.str(f).to_string();
    let acct = |f: u32| r.int(f).unwrap_or(-1);
    Ok(match table {
        t::CHECKS => {
            let amt = r.num(176);
            let (payee, memo) = (s(175), s(400));
            let splits = children(c, table, id, rel::CHECK_SPLITS, t::CHECK_SPLITS)?;
            let split_sum: f64 = splits.iter().map(|x| x.num(189)).sum();
            let mut v = vec![(acct(177), -amt, payee.clone(), memo.clone())];
            v.extend(splits.iter().map(|x| (x.int(188).unwrap_or(-1), x.num(189), payee.clone(), memo.clone())));
            if (amt - split_sum).abs() > 0.004 {
                v.push((acct(178), amt - split_sum, payee, memo));
            }
            (s(179), v)
        }
        t::RECV_CHECKS => {
            let amt = r.num(291);
            let payee = s(290);
            let splits = children(c, table, id, rel::RECV_SPLITS, t::RECV_SPLITS)?;
            let split_sum: f64 = splits.iter().map(|x| x.num(295)).sum();
            let mut v = vec![(acct(292), amt, payee.clone(), String::new())];
            v.extend(splits.iter().map(|x| (x.int(294).unwrap_or(-1), -x.num(295), payee.clone(), String::new())));
            if (amt - split_sum).abs() > 0.004 {
                v.push((acct(293), -(amt - split_sum), payee, String::new()));
            }
            (s(288), v)
        }
        t::TRANSFERS => {
            let amt = r.num(183);
            let memo = s(196);
            (s(180), vec![(acct(181), -amt, "Transfer".into(), memo.clone()), (acct(182), amt, "Transfer".into(), memo)])
        }
        t::JOURNAL => {
            let desc = s(306);
            let lis = children(c, table, id, rel::JOURNAL_LI, t::JOURNAL_LI)?;
            (s(300), lis.iter().map(|x| (x.int(302).unwrap_or(-1), x.num(305) - x.num(303), desc.clone(), String::new())).collect())
        }
        t::DEPOSITS => {
            // Deposits move money that was first received into Undeposited Checks.
            let lis = children(c, table, id, rel::DEPOSIT_LI, t::DEPOSIT_LI)?;
            let total: f64 = lis.iter().map(|x| x.num(277)).sum();
            let mut v = vec![(acct(274), total, "Deposit".to_string(), String::new())];
            v.extend(lis.iter().map(|x| (undeposited, -x.num(277), x.str(276).to_string(), String::new())));
            (s(273), v)
        }
        t::PAY_CARD => {
            let (p, i) = (r.num(195), r.num(239));
            let memo = s(197);
            let mut v = vec![(acct(193), -(p + i), "Card payment".into(), memo.clone()), (acct(194), p, "Card payment".into(), memo.clone())];
            if i.abs() > 0.004 {
                v.push((acct(240), i, "Card interest".into(), memo));
            }
            (s(191), v)
        }
        t::LOANS => {
            let amt = r.num(244);
            let desc = s(241);
            (s(198), vec![(acct(243), amt, desc.clone(), String::new()), (acct(199), -amt, desc, String::new())])
        }
        _ => (String::new(), vec![]),
    })
}

const TABLES: [u32; 7] = [t::CHECKS, t::RECV_CHECKS, t::TRANSFERS, t::JOURNAL, t::DEPOSITS, t::PAY_CARD, t::LOANS];

/// Incremental by default: new records are fetched, deleted ones dropped.
/// `full` re-reads everything so edits made in Fahrenheit are picked up.
pub fn sync_ledger(conn: &mut Connection, c: &Client, full: bool) -> Result<SyncSummary> {
    let mut sum = SyncSummary { accounts: sync_accounts(conn, c)?, ..Default::default() };
    let undeposited: i64 = conn
        .query_row("SELECT id FROM accounts WHERE name LIKE 'Undeposited%' ORDER BY id LIMIT 1", [], |r| r.get(0))
        .unwrap_or(-1);
    for table in TABLES {
        let remote = c.search(table, &[])?;
        let local: Vec<i64> = {
            let mut st = conn.prepare("SELECT DISTINCT src_id FROM ledger WHERE src_table=?1")?;
            let v = st.query_map([table], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
            v
        };
        let remote_set: std::collections::HashSet<i64> = remote.iter().copied().collect();
        let local_set: std::collections::HashSet<i64> = local.iter().copied().collect();
        let tx = conn.transaction()?;
        for id in local.iter().filter(|id| !remote_set.contains(id)) {
            sum.removed += tx.execute("DELETE FROM ledger WHERE src_table=?1 AND src_id=?2", params![table, id])?;
        }
        for id in remote.iter().filter(|id| full || !local_set.contains(id)) {
            let rec = c.get_record(table, *id)?;
            let (date, lines) = lines_for(c, table, *id, &rec, undeposited)?;
            tx.execute("DELETE FROM ledger WHERE src_table=?1 AND src_id=?2", params![table, id])?;
            let balance: f64 = lines.iter().map(|l| l.1).sum();
            if date.is_empty() || lines.iter().any(|l| l.0 < 0) || balance.abs() > 0.01 {
                sum.skipped.push(format!("table {table} #{id}: incomplete or unbalanced record"));
                continue;
            }
            for (n, (acct, amt, payee, memo)) in lines.iter().enumerate() {
                if amt.abs() < 0.005 {
                    continue;
                }
                tx.execute(
                    "INSERT INTO ledger(src_table, src_id, line, date, account_id, amount, payee, memo) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                    params![table, id, n as i64, &date[..10.min(date.len())], acct, (amt * 100.0).round() / 100.0, payee, memo],
                )?;
                sum.lines += 1;
            }
            sum.records += 1;
        }
        tx.commit()?;
    }
    crate::db::set_setting(conn, "last_sync", &crate::db::now())?;
    Ok(sum)
}
