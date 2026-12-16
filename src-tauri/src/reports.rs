//! Report queries over the mirrored ledger, recurring-payment detection and
//! the cash-flow forecast used by the Plan view.

use crate::error::Result;
use chrono::{Datelike, Duration, Months, NaiveDate};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Serialize)]
pub struct Account {
    pub id: i64,
    pub number: String,
    pub name: String,
    pub kind: String,
    pub parent: i64,
    pub inst_number: String,
}

pub fn accounts(conn: &Connection) -> Result<Vec<Account>> {
    let mut st = conn.prepare("SELECT id, number, name, kind, parent, inst_number FROM accounts ORDER BY number, name")?;
    let v = st
        .query_map([], |r| Ok(Account { id: r.get(0)?, number: r.get(1)?, name: r.get(2)?, kind: r.get(3)?, parent: r.get(4)?, inst_number: r.get(5)? }))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

#[derive(Serialize)]
pub struct MonthTotal {
    pub account_id: i64,
    pub month: String,
    pub amount: f64,
    pub count: i64,
}

/// Net debit per account per month (expenses positive, income negative).
pub fn month_totals(conn: &Connection, from: &str, to: &str) -> Result<Vec<MonthTotal>> {
    let mut st = conn.prepare(
        "SELECT account_id, substr(date,1,7) m, ROUND(SUM(amount),2), COUNT(*) FROM ledger WHERE date BETWEEN ?1 AND ?2 GROUP BY account_id, m ORDER BY m",
    )?;
    let v = st
        .query_map(params![from, to], |r| Ok(MonthTotal { account_id: r.get(0)?, month: r.get(1)?, amount: r.get(2)?, count: r.get(3)? }))?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

/// Balance of every account as of a date (debit-positive).
pub fn balances(conn: &Connection, as_of: &str) -> Result<HashMap<i64, f64>> {
    let mut st = conn.prepare("SELECT account_id, ROUND(SUM(amount),2) FROM ledger WHERE date <= ?1 GROUP BY account_id")?;
    let v = st.query_map([as_of], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

#[derive(Deserialize, Default)]
pub struct LineFilter {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub accounts: Vec<i64>,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Serialize)]
pub struct LedgerLine {
    pub src_table: i64,
    pub src_id: i64,
    pub date: String,
    pub account_id: i64,
    pub amount: f64,
    pub payee: String,
    pub memo: String,
    /// The other accounts in the same entry (e.g. the bank paid from).
    pub counter: Vec<i64>,
}

pub fn lines(conn: &Connection, f: &LineFilter) -> Result<Vec<LedgerLine>> {
    let acct_list = f.accounts.iter().map(|a| a.to_string()).collect::<Vec<_>>().join(",");
    let sql = format!(
        "SELECT l.src_table, l.src_id, l.date, l.account_id, l.amount, l.payee, l.memo,
                (SELECT GROUP_CONCAT(o.account_id) FROM ledger o WHERE o.src_table=l.src_table AND o.src_id=l.src_id AND o.account_id<>l.account_id)
         FROM ledger l WHERE l.date BETWEEN ?1 AND ?2 {} AND (?3 = '' OR l.payee LIKE '%'||?3||'%' OR l.memo LIKE '%'||?3||'%')
         ORDER BY l.date DESC, l.src_id DESC LIMIT ?4",
        if f.accounts.is_empty() { String::new() } else { format!("AND l.account_id IN ({acct_list})") }
    );
    let mut st = conn.prepare(&sql)?;
    let v = st
        .query_map(params![f.from, f.to, f.text, f.limit.unwrap_or(5000)], |r| {
            let counter: Option<String> = r.get(7)?;
            Ok(LedgerLine {
                src_table: r.get(0)?,
                src_id: r.get(1)?,
                date: r.get(2)?,
                account_id: r.get(3)?,
                amount: r.get(4)?,
                payee: r.get(5)?,
                memo: r.get(6)?,
                counter: counter.unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect(),
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

// ---------------------------------------------------------------- recurring

#[derive(Serialize, Clone, Debug)]
pub struct Recurring {
    pub key: String,
    pub payee: String,
    pub account_id: i64,
    pub cadence: String,
    /// Signed cash effect per occurrence (bills negative, income positive).
    pub amount: f64,
    pub variable: bool,
    pub count: usize,
    pub last_date: String,
    pub next_date: String,
}

fn cadence_of(days: f64) -> Option<(&'static str, i64)> {
    [("weekly", 5.0, 9.0, 7), ("biweekly", 12.0, 17.0, 14), ("monthly", 26.0, 35.0, 30), ("quarterly", 80.0, 100.0, 91), ("yearly", 340.0, 390.0, 365)]
        .iter()
        .find(|(_, lo, hi, _)| days >= *lo && days <= *hi)
        .map(|(n, _, _, d)| (*n, *d))
}

pub fn step(d: NaiveDate, cadence: &str) -> NaiveDate {
    match cadence {
        "weekly" => d + Duration::days(7),
        "biweekly" => d + Duration::days(14),
        "monthly" => d.checked_add_months(Months::new(1)).unwrap_or(d + Duration::days(30)),
        "quarterly" => d.checked_add_months(Months::new(3)).unwrap_or(d + Duration::days(91)),
        "yearly" => d.checked_add_months(Months::new(12)).unwrap_or(d + Duration::days(365)),
        _ => d + Duration::days(36500),
    }
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Finds payees that repeat on a regular schedule in income/expense accounts.
pub fn detect_recurring(conn: &Connection, today: NaiveDate) -> Result<Vec<Recurring>> {
    let since = (today - Duration::days(450)).to_string();
    let mut st = conn.prepare(
        "SELECT l.date, l.account_id, l.amount, l.payee FROM ledger l JOIN accounts a ON a.id=l.account_id
         WHERE a.kind IN ('Expenses','Revenue') AND l.date >= ?1 AND l.payee <> '' ORDER BY l.date",
    )?;
    let rows: Vec<(String, i64, f64, String)> =
        st.query_map([since], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<std::result::Result<_, _>>()?;
    let mut groups: HashMap<(String, i64), Vec<(NaiveDate, f64, String)>> = HashMap::new();
    for (d, acct, amt, payee) in rows {
        if let Ok(date) = NaiveDate::parse_from_str(&d, "%Y-%m-%d") {
            let key = payee.to_lowercase().split_whitespace().take(3).collect::<Vec<_>>().join(" ");
            // Expense debit (+) is cash out (-), revenue credit (-) is cash in (+).
            groups.entry((key, acct)).or_default().push((date, -amt, payee));
        }
    }
    let mut out = vec![];
    for ((key, acct), mut v) in groups {
        // Same-day charges for one merchant count as one occurrence.
        v.sort_by_key(|x| x.0);
        let mut merged: Vec<(NaiveDate, f64, String)> = vec![];
        for x in v {
            match merged.last_mut() {
                Some(last) if last.0 == x.0 => last.1 += x.1,
                _ => merged.push(x),
            }
        }
        if merged.len() < 3 {
            continue;
        }
        let mut gaps: Vec<f64> = merged.windows(2).map(|w| (w[1].0 - w[0].0).num_days() as f64).collect();
        let m = median(&mut gaps.clone());
        let Some((cadence, _)) = cadence_of(m) else { continue };
        let regular = gaps.iter_mut().filter(|g| (**g - m).abs() <= m * 0.35).count() as f64 / gaps.len() as f64;
        if regular < 0.6 {
            continue;
        }
        let mut amts: Vec<f64> = merged.iter().map(|x| x.1.abs()).collect();
        let med = median(&mut amts);
        let spread = amts.iter().map(|a| (a - med).abs()).sum::<f64>() / amts.len() as f64;
        let recent: Vec<f64> = merged.iter().rev().take(3).map(|x| x.1).collect();
        let amount = (recent.iter().sum::<f64>() / recent.len() as f64 * 100.0).round() / 100.0;
        let last = merged.last().unwrap();
        let mut next = step(last.0, cadence);
        // Skip schedules that have clearly stopped.
        if next + Duration::days((m * 0.6) as i64) < today {
            continue;
        }
        while next < today {
            next = step(next, cadence);
        }
        out.push(Recurring {
            key,
            payee: last.2.clone(),
            account_id: acct,
            cadence: cadence.into(),
            amount,
            variable: med > 0.0 && spread / med > 0.15,
            count: merged.len(),
            last_date: last.0.to_string(),
            next_date: next.to_string(),
        });
    }
    out.sort_by(|a, b| a.next_date.cmp(&b.next_date));
    Ok(out)
}

// ---------------------------------------------------------------- forecast

#[derive(Serialize, Deserialize, Clone)]
pub struct Plan {
    pub id: i64,
    pub name: String,
    pub account_id: Option<i64>,
    pub amount: f64,
    pub start: String,
    pub every: String,
    pub until: Option<String>,
    pub enabled: bool,
}

pub fn plans(conn: &Connection) -> Result<Vec<Plan>> {
    let mut st = conn.prepare("SELECT id, name, account_id, amount, start, every, until, enabled FROM plans ORDER BY start")?;
    let v = st
        .query_map([], |r| {
            Ok(Plan {
                id: r.get(0)?,
                name: r.get(1)?,
                account_id: r.get(2)?,
                amount: r.get(3)?,
                start: r.get(4)?,
                every: r.get(5)?,
                until: r.get(6)?,
                enabled: r.get::<_, i64>(7)? == 1,
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

#[derive(Deserialize)]
pub struct ForecastInput {
    pub days: i64,
    /// Recurring keys ("key|account") the user switched off.
    #[serde(default)]
    pub excluded: Vec<String>,
    #[serde(default)]
    pub include_budgets: bool,
}

#[derive(Serialize)]
pub struct ForecastEvent {
    pub date: String,
    pub name: String,
    pub amount: f64,
    pub source: String,
}

#[derive(Serialize)]
pub struct Forecast {
    pub start_balance: f64,
    pub cash_accounts: Vec<i64>,
    pub series: Vec<(String, f64)>,
    pub events: Vec<ForecastEvent>,
    pub low_point: (String, f64),
    pub budget_daily: f64,
}

/// Cash accounts are the Fahrenheit accounts bound to bank profiles marked as cash.
pub fn cash_accounts(conn: &Connection) -> Result<Vec<i64>> {
    let mut st = conn.prepare("SELECT DISTINCT account_id FROM profiles WHERE is_cash=1 AND account_id IS NOT NULL")?;
    let v = st.query_map([], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
    Ok(v)
}

pub fn forecast(conn: &Connection, input: &ForecastInput, today: NaiveDate) -> Result<Forecast> {
    let cash = cash_accounts(conn)?;
    let bal = balances(conn, &today.to_string())?;
    let start_balance: f64 = cash.iter().map(|a| bal.get(a).copied().unwrap_or(0.0)).sum();
    let end = today + Duration::days(input.days.clamp(7, 730));
    let mut events = vec![];

    let recurring = detect_recurring(conn, today)?;
    let mut recurring_monthly_by_acct: HashMap<i64, f64> = HashMap::new();
    for r in recurring.iter().filter(|r| !input.excluded.contains(&format!("{}|{}", r.key, r.account_id))) {
        let per_month = match r.cadence.as_str() {
            "weekly" => 52.0 / 12.0,
            "biweekly" => 26.0 / 12.0,
            "monthly" => 1.0,
            "quarterly" => 1.0 / 3.0,
            _ => 1.0 / 12.0,
        };
        *recurring_monthly_by_acct.entry(r.account_id).or_default() += -r.amount * per_month;
        let mut d = NaiveDate::parse_from_str(&r.next_date, "%Y-%m-%d").unwrap_or(today);
        while d <= end {
            events.push(ForecastEvent { date: d.to_string(), name: r.payee.clone(), amount: r.amount, source: format!("recurring {}", r.cadence) });
            d = step(d, &r.cadence);
        }
    }
    for p in plans(conn)?.into_iter().filter(|p| p.enabled) {
        let Ok(mut d) = NaiveDate::parse_from_str(&p.start, "%Y-%m-%d") else { continue };
        let until = p.until.as_deref().and_then(|u| NaiveDate::parse_from_str(u, "%Y-%m-%d").ok()).unwrap_or(end);
        while d <= end && d <= until {
            if d >= today {
                events.push(ForecastEvent { date: d.to_string(), name: p.name.clone(), amount: p.amount, source: "plan".into() });
            }
            if p.every == "once" {
                break;
            }
            d = step(d, &p.every);
        }
    }

    // Budgeted spending not already covered by recurring bills, spread evenly per day.
    let mut budget_daily = 0.0;
    if input.include_budgets {
        let mut st = conn.prepare("SELECT account_id, amount FROM budgets WHERE month='*'")?;
        let budgets: Vec<(i64, f64)> = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
        for (acct, amt) in budgets {
            let covered = recurring_monthly_by_acct.get(&acct).copied().unwrap_or(0.0).max(0.0);
            budget_daily += (amt - covered).max(0.0) * 12.0 / 365.0;
        }
    }

    events.sort_by(|a, b| a.date.cmp(&b.date));
    let mut by_day: HashMap<String, f64> = HashMap::new();
    for e in &events {
        *by_day.entry(e.date.clone()).or_default() += e.amount;
    }
    let mut series = vec![];
    let mut balance = start_balance;
    let mut low = (today.to_string(), start_balance);
    let mut d = today;
    while d <= end {
        if d > today {
            balance -= budget_daily;
        }
        balance += by_day.get(&d.to_string()).copied().unwrap_or(0.0);
        let b = (balance * 100.0).round() / 100.0;
        if b < low.1 {
            low = (d.to_string(), b);
        }
        // Weekly points keep long horizons light; every day for short ones.
        if input.days <= 120 || d.weekday() == chrono::Weekday::Mon || d == end {
            series.push((d.to_string(), b));
        }
        d += Duration::days(1);
    }
    Ok(Forecast { start_balance: (start_balance * 100.0).round() / 100.0, cash_accounts: cash, series, events, low_point: low, budget_daily: (budget_daily * 100.0).round() / 100.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn seed() -> Connection {
        let c = db::memory();
        c.execute_batch(
            "INSERT INTO accounts VALUES (131,'11010','Checking','Assets',2,''),(161,'50200','Phone','Expenses',13,''),(145,'40100','Pay','Revenue',9,'');
             INSERT INTO profiles(name, account_id) VALUES ('Checking',131);",
        )
        .unwrap();
        let mut n = 0;
        let mut add = |date: &str, acct: i64, amt: f64, payee: &str| {
            n += 1;
            c.execute("INSERT INTO ledger VALUES (28,?1,0,?2,?3,?4,?5,'')", params![n, date, acct, amt, payee]).unwrap();
            c.execute("INSERT INTO ledger VALUES (28,?1,1,?2,131,?3,?4,'')", params![n, date, -amt, payee]).unwrap();
        };
        for m in 6..=11 {
            add(&format!("2026-{m:02}-11"), 161, 55.0, "US Mobile");
            add(&format!("2026-{m:02}-01"), 145, -2000.0, "Payroll");
            let day = [1, 20, 3, 28, 9, 15][m as usize - 6];
            add(&format!("2026-{m:02}-{day:02}"), 161, 7.0 + m as f64, "Random Shop");
        }
        drop(add);
        c
    }

    #[test]
    fn finds_monthly_bills_and_income() {
        let c = seed();
        let r = detect_recurring(&c, NaiveDate::from_ymd_opt(2026, 12, 5).unwrap()).unwrap();
        let mobile = r.iter().find(|x| x.payee == "US Mobile").unwrap();
        assert_eq!((mobile.cadence.as_str(), mobile.amount, mobile.next_date.as_str()), ("monthly", -55.0, "2026-12-11"));
        let pay = r.iter().find(|x| x.payee == "Payroll").unwrap();
        assert_eq!((pay.amount, pay.next_date.as_str()), (2000.0, "2027-01-01"));
    }

    #[test]
    fn forecast_projects_balance() {
        let c = seed();
        let today = NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
        let f = forecast(&c, &ForecastInput { days: 60, excluded: vec![], include_budgets: false }, today).unwrap();
        let start = f.start_balance;
        let end = f.series.last().unwrap().1;
        // Two US Mobile bills (Dec 11, Jan 11) and two paychecks (Jan 1, Feb 1) fall inside 60 days.
        assert!((end - (start - 110.0 + 4000.0)).abs() < 0.01, "{start} -> {end}");
        assert!(f.events.iter().all(|e| e.name != "Random Shop"));
        assert_eq!(f.low_point.0, "2026-12-11");
    }
}
