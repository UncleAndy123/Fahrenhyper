//! Tauri commands: the only surface the UI can call.

use crate::error::{msg, Result};
use crate::fahrenheit::{self, t, Client};
use crate::{db, guess, import, posting, reports, sync};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::State;

pub struct AppState(pub Mutex<Connection>);

fn with<T>(s: &State<AppState>, f: impl FnOnce(&mut Connection) -> Result<T>) -> Result<T> {
    let mut c = s.0.lock().map_err(|_| msg("Database is busy"))?;
    f(&mut c)
}

fn client(conn: &Connection) -> Result<Client> {
    let url = db::get_setting(conn, "api_url")?.unwrap_or_else(|| "http://localhost:8088".into());
    let company = db::get_setting(conn, "company")?.unwrap_or_default();
    Client::connect(&url, &company)
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

// ------------------------------------------------------------------ settings

#[derive(Serialize, Deserialize)]
pub struct Settings {
    pub api_url: String,
    pub company: String,
    pub last_sync: String,
}

#[tauri::command]
pub fn get_settings(s: State<AppState>) -> Result<Settings> {
    with(&s, |c| {
        Ok(Settings {
            api_url: db::get_setting(c, "api_url")?.unwrap_or_else(|| "http://localhost:8088".into()),
            company: db::get_setting(c, "company")?.unwrap_or_default(),
            last_sync: db::get_setting(c, "last_sync")?.unwrap_or_default(),
        })
    })
}

#[tauri::command]
pub fn save_settings(s: State<AppState>, api_url: String, company: String) -> Result<()> {
    let url = fahrenheit::validate_loopback(&api_url)?;
    with(&s, |c| {
        db::set_setting(c, "api_url", &url)?;
        db::set_setting(c, "company", company.trim())
    })
}

#[tauri::command]
pub fn test_connection(s: State<AppState>) -> Result<String> {
    with(&s, |c| client(c).map(|_| "Connected: company name verified.".into()))
}

// ------------------------------------------------------------------ profiles

#[derive(Serialize, Deserialize)]
pub struct Profile {
    pub id: Option<i64>,
    pub name: String,
    pub account_id: Option<i64>,
    pub card_hint: String,
    pub invert_sign: bool,
    pub is_cash: bool,
}

#[tauri::command]
pub fn list_profiles(s: State<AppState>) -> Result<Vec<Profile>> {
    with(&s, |c| {
        let mut st = c.prepare("SELECT id, name, account_id, card_hint, invert_sign, is_cash FROM profiles ORDER BY name")?;
        let v = st
            .query_map([], |r| {
                Ok(Profile {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    account_id: r.get(2)?,
                    card_hint: r.get(3)?,
                    invert_sign: r.get::<_, i64>(4)? == 1,
                    is_cash: r.get::<_, i64>(5)? == 1,
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(v)
    })
}

#[tauri::command]
pub fn save_profile(s: State<AppState>, p: Profile) -> Result<i64> {
    with(&s, |c| {
        match p.id {
            Some(id) => {
                c.execute(
                    "UPDATE profiles SET name=?1, account_id=?2, card_hint=?3, invert_sign=?4, is_cash=?5 WHERE id=?6",
                    params![p.name, p.account_id, p.card_hint, p.invert_sign, p.is_cash, id],
                )?;
                Ok(id)
            }
            None => {
                c.execute(
                    "INSERT INTO profiles(name, account_id, card_hint, invert_sign, is_cash) VALUES (?1,?2,?3,?4,?5)",
                    params![p.name, p.account_id, p.card_hint, p.invert_sign, p.is_cash],
                )?;
                Ok(c.last_insert_rowid())
            }
        }
    })
}

#[tauri::command]
pub fn delete_profile(s: State<AppState>, id: i64) -> Result<()> {
    with(&s, |c| {
        let posted: i64 = c.query_row("SELECT COUNT(*) FROM txns WHERE profile_id=?1 AND status='posted'", [id], |r| r.get(0))?;
        if posted > 0 {
            return Err(msg("This profile has posted transactions; it is kept for history."));
        }
        c.execute("DELETE FROM profiles WHERE id=?1", [id])?;
        Ok(())
    })
}

// ------------------------------------------------------------------ import

#[derive(Serialize)]
pub struct FileGuess {
    pub profile_id: Option<i64>,
    pub card_hint: Option<String>,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub rows: usize,
}

/// Peeks at a CSV and suggests the profile by its masked card number.
#[tauri::command]
pub fn inspect_csv(s: State<AppState>, path: String) -> Result<FileGuess> {
    let p = import::parse(&std::fs::read(&path)?)?;
    let profile_id = match &p.card_hint {
        Some(h) => with(&s, |c| Ok(c.query_row("SELECT id FROM profiles WHERE card_hint=?1", [h], |r| r.get(0)).ok()))?,
        None => None,
    };
    let dates = p.rows.iter().map(|r| r.date).chain(p.balances.iter().map(|b| b.0));
    Ok(FileGuess {
        profile_id,
        card_hint: p.card_hint.clone(),
        date_from: dates.clone().min().map(|d| d.to_string()),
        date_to: dates.max().map(|d| d.to_string()),
        rows: p.rows.len(),
    })
}

#[tauri::command]
pub fn import_csv(s: State<AppState>, profile_id: i64, path: String) -> Result<import::ImportResult> {
    let bytes = std::fs::read(&path)?;
    let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(path.clone());
    with(&s, |c| import::import(c, profile_id, &name, &bytes))
}

#[derive(Serialize)]
pub struct ImportRow {
    pub id: i64,
    pub profile: String,
    pub file_name: String,
    pub imported_at: String,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub rows_total: i64,
    pub rows_new: i64,
    pub rows_dup: i64,
    pub pending: i64,
}

#[tauri::command]
pub fn list_imports(s: State<AppState>) -> Result<Vec<ImportRow>> {
    with(&s, |c| {
        let mut st = c.prepare(
            "SELECT i.id, p.name, i.file_name, i.imported_at, i.date_from, i.date_to, i.rows_total, i.rows_new, i.rows_dup,
                    (SELECT COUNT(*) FROM txns t WHERE t.import_id=i.id AND t.status='pending')
             FROM imports i JOIN profiles p ON p.id=i.profile_id ORDER BY i.imported_at DESC",
        )?;
        let v = st
            .query_map([], |r| {
                Ok(ImportRow {
                    id: r.get(0)?,
                    profile: r.get(1)?,
                    file_name: r.get(2)?,
                    imported_at: r.get(3)?,
                    date_from: r.get(4)?,
                    date_to: r.get(5)?,
                    rows_total: r.get(6)?,
                    rows_new: r.get(7)?,
                    rows_dup: r.get(8)?,
                    pending: r.get(9)?,
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(v)
    })
}

/// Removes an import and its not-yet-posted lines. Posted lines are never touched.
#[tauri::command]
pub fn undo_import(s: State<AppState>, id: i64) -> Result<usize> {
    with(&s, |c| {
        let tx = c.transaction()?;
        let n = tx.execute("DELETE FROM txns WHERE import_id=?1 AND status IN ('pending','ignored','approved')", [id])?;
        tx.execute("DELETE FROM imports WHERE id=?1 AND NOT EXISTS (SELECT 1 FROM txns WHERE import_id=?1)", [id])?;
        tx.commit()?;
        Ok(n)
    })
}

#[tauri::command]
pub fn coverage(s: State<AppState>) -> Result<Vec<import::Coverage>> {
    with(&s, |c| import::coverage(c))
}

// ------------------------------------------------------------------ transactions

#[derive(Serialize, Deserialize, Clone)]
pub struct Split {
    pub account_id: Option<i64>,
    pub amount: f64,
    #[serde(default)]
    pub memo: String,
}

#[derive(Serialize)]
pub struct Txn {
    pub id: i64,
    pub profile_id: i64,
    pub date: String,
    pub amount: f64,
    pub raw_desc: String,
    pub reference: String,
    pub bank_category: String,
    pub payee: String,
    pub memo: String,
    pub kind: String,
    pub status: String,
    pub class_id: Option<i64>,
    pub guess_source: String,
    pub confidence: f64,
    pub note: String,
    pub error: String,
    pub allow_dup: bool,
    pub posted_table: Option<i64>,
    pub posted_id: Option<i64>,
    pub posted_at: Option<String>,
    pub splits: Vec<Split>,
}

fn load_txns(c: &Connection, status: &str) -> Result<Vec<Txn>> {
    let order = if status == "posted" { "date DESC, id DESC" } else { "date, id" };
    let mut st = c.prepare(&format!(
        "SELECT id, profile_id, date, amount, raw_desc, ref, bank_category, payee, memo, kind, status, class_id, guess_source,
                confidence, note, error, allow_dup, posted_table, posted_id, posted_at
         FROM txns WHERE status=?1 ORDER BY {order} LIMIT 2000"
    ))?;
    let mut v: Vec<Txn> = st
        .query_map([status], |r| {
            Ok(Txn {
                id: r.get(0)?,
                profile_id: r.get(1)?,
                date: r.get(2)?,
                amount: r.get(3)?,
                raw_desc: r.get(4)?,
                reference: r.get(5)?,
                bank_category: r.get(6)?,
                payee: r.get(7)?,
                memo: r.get(8)?,
                kind: r.get(9)?,
                status: r.get(10)?,
                class_id: r.get(11)?,
                guess_source: r.get(12)?,
                confidence: r.get(13)?,
                note: r.get(14)?,
                error: r.get(15)?,
                allow_dup: r.get::<_, i64>(16)? == 1,
                posted_table: r.get(17)?,
                posted_id: r.get(18)?,
                posted_at: r.get(19)?,
                splits: vec![],
            })
        })?
        .collect::<std::result::Result<_, _>>()?;
    let mut st = c.prepare("SELECT account_id, amount, memo FROM splits WHERE txn_id=?1 ORDER BY id")?;
    for t in &mut v {
        t.splits = st
            .query_map([t.id], |r| Ok(Split { account_id: r.get(0)?, amount: r.get(1)?, memo: r.get(2)? }))?
            .collect::<std::result::Result<_, _>>()?;
    }
    Ok(v)
}

#[tauri::command]
pub fn list_txns(s: State<AppState>, status: String) -> Result<Vec<Txn>> {
    with(&s, |c| load_txns(c, &status))
}

#[derive(Deserialize)]
pub struct TxnEdit {
    pub id: i64,
    pub date: String,
    pub payee: String,
    pub memo: String,
    pub kind: String,
    pub class_id: Option<i64>,
    pub allow_dup: bool,
    pub splits: Vec<Split>,
}

/// Saves a hand edit. Edited lines keep your choices and are no longer re-guessed.
#[tauri::command]
pub fn update_txn(s: State<AppState>, e: TxnEdit) -> Result<()> {
    if !["expense", "income", "transfer", "journal"].contains(&e.kind.as_str()) {
        return Err(msg("Unknown kind"));
    }
    if import::parse_date(&e.date).is_none() {
        return Err(msg("Invalid date"));
    }
    with(&s, |c| {
        let tx = c.transaction()?;
        let status: String = tx.query_row("SELECT status FROM txns WHERE id=?1", [e.id], |r| r.get(0))?;
        if status == "posted" {
            return Err(msg("Posted lines are edited in Fahrenheit; run Sync to refresh reports."));
        }
        tx.execute(
            "UPDATE txns SET date=?1, payee=?2, memo=?3, kind=?4, class_id=?5, allow_dup=?6, guess_source='manual', confidence=1, error='' WHERE id=?7",
            params![e.date, e.payee.trim(), e.memo, e.kind, e.class_id, e.allow_dup, e.id],
        )?;
        tx.execute("DELETE FROM splits WHERE txn_id=?1", [e.id])?;
        for sp in &e.splits {
            tx.execute("INSERT INTO splits(txn_id, account_id, amount, memo) VALUES (?1,?2,?3,?4)", params![e.id, sp.account_id, sp.amount.abs(), sp.memo])?;
        }
        tx.commit()?;
        Ok(())
    })
}

/// Approves lines (each needs every split assigned), learns from them and
/// re-guesses the rest of the inbox.
#[tauri::command]
pub fn approve(s: State<AppState>, ids: Vec<i64>) -> Result<usize> {
    with(&s, |c| {
        let tx = c.transaction()?;
        let mut n = 0;
        for id in &ids {
            let missing: i64 = tx.query_row(
                "SELECT (SELECT COUNT(*) FROM splits WHERE txn_id=?1 AND account_id IS NULL) + (SELECT COUNT(*)=0 FROM splits WHERE txn_id=?1)",
                [id],
                |r| r.get(0),
            )?;
            if missing > 0 {
                continue;
            }
            n += tx.execute("UPDATE txns SET status='approved', error='' WHERE id=?1 AND status='pending'", [id])?;
            guess::learn(&tx, *id)?;
        }
        guess::reguess_pending(&tx)?;
        tx.commit()?;
        Ok(n)
    })
}

#[tauri::command]
pub fn set_status(s: State<AppState>, ids: Vec<i64>, status: String) -> Result<usize> {
    if !["pending", "ignored"].contains(&status.as_str()) {
        return Err(msg("Only pending or ignored can be set directly"));
    }
    with(&s, |c| {
        let mut n = 0;
        for id in ids {
            n += c.execute("UPDATE txns SET status=?1, error='' WHERE id=?2 AND status<>'posted'", params![status, id])?;
        }
        Ok(n)
    })
}

#[tauri::command]
pub fn reguess(s: State<AppState>) -> Result<usize> {
    with(&s, |c| guess::reguess_pending(c))
}

#[tauri::command]
pub fn post_ready(s: State<AppState>) -> Result<posting::PostSummary> {
    with(&s, |c| {
        let cl = client(c)?;
        posting::post_ready(c, &cl)
    })
}

// ------------------------------------------------------------------ Fahrenheit data

#[tauri::command]
pub fn sync_now(s: State<AppState>, full: bool) -> Result<sync::SyncSummary> {
    with(&s, |c| {
        let cl = client(c)?;
        sync::sync_ledger(c, &cl, full)
    })
}

#[tauri::command]
pub fn list_accounts(s: State<AppState>) -> Result<Vec<reports::Account>> {
    with(&s, |c| reports::accounts(c))
}

#[tauri::command]
pub fn list_classes(s: State<AppState>) -> Result<Vec<(i64, String)>> {
    with(&s, |c| {
        let mut st = c.prepare("SELECT id, name FROM classes ORDER BY name")?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<std::result::Result<_, _>>()?;
        Ok(v)
    })
}

/// Creates a chart account in Fahrenheit, then refreshes the local copy.
#[tauri::command]
pub fn create_account(s: State<AppState>, name: String, number: String, kind: String, parent: i64) -> Result<i64> {
    if name.trim().is_empty() {
        return Err(msg("Account name is required"));
    }
    if !["Assets", "Liabilities", "Equity", "Revenue", "Expenses"].contains(&kind.as_str()) {
        return Err(msg("Unknown account type"));
    }
    with(&s, |c| {
        let cl = client(c)?;
        let fresh = cl.new_record(t::CHART)?;
        let id = fresh.id().ok_or_else(|| msg("Fahrenheit did not return a new account id"))?;
        cl.save(t::CHART, id, &[(54, name.trim().to_string()), (57, number.trim().to_string()), (55, kind), (56, parent.to_string())])?;
        sync::sync_accounts(c, &cl)?;
        Ok(id)
    })
}

// ------------------------------------------------------------------ rules

#[derive(Serialize, Deserialize)]
pub struct Rule {
    pub id: Option<i64>,
    pub matcher: String,
    pub pattern: String,
    pub account_id: Option<i64>,
    pub kind: Option<String>,
    pub payee_name: String,
    pub class_id: Option<i64>,
    pub priority: i64,
    pub learned: bool,
    pub hits: i64,
}

#[tauri::command]
pub fn list_rules(s: State<AppState>) -> Result<Vec<Rule>> {
    with(&s, |c| {
        let mut st = c.prepare("SELECT id, match, pattern, account_id, kind, payee_name, class_id, priority, learned, hits FROM rules ORDER BY learned, priority DESC, pattern")?;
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
                    priority: r.get(7)?,
                    learned: r.get::<_, i64>(8)? == 1,
                    hits: r.get(9)?,
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(v)
    })
}

#[tauri::command]
pub fn save_rule(s: State<AppState>, r: Rule) -> Result<()> {
    if r.matcher == "regex" {
        regex::Regex::new(&r.pattern).map_err(|e| msg(format!("Invalid pattern: {e}")))?;
    }
    if !["contains", "regex", "payee"].contains(&r.matcher.as_str()) || r.pattern.trim().is_empty() {
        return Err(msg("A rule needs a match type and a pattern"));
    }
    with(&s, |c| {
        let pattern = if r.matcher == "payee" { r.pattern.trim().to_uppercase() } else { r.pattern.trim().to_string() };
        match r.id {
            Some(id) => c.execute(
                "UPDATE rules SET match=?1, pattern=?2, account_id=?3, kind=?4, payee_name=?5, class_id=?6, priority=?7, learned=0, updated_at=?8 WHERE id=?9",
                params![r.matcher, pattern, r.account_id, r.kind, r.payee_name, r.class_id, r.priority, db::now(), id],
            )?,
            None => c.execute(
                "INSERT INTO rules(match, pattern, account_id, kind, payee_name, class_id, priority, learned, updated_at) VALUES (?1,?2,?3,?4,?5,?6,?7,0,?8)",
                params![r.matcher, pattern, r.account_id, r.kind, r.payee_name, r.class_id, r.priority, db::now()],
            )?,
        };
        guess::reguess_pending(c)?;
        Ok(())
    })
}

#[tauri::command]
pub fn delete_rule(s: State<AppState>, id: i64) -> Result<()> {
    with(&s, |c| {
        c.execute("DELETE FROM rules WHERE id=?1", [id])?;
        guess::reguess_pending(c)?;
        Ok(())
    })
}

// ------------------------------------------------------------------ reports

#[tauri::command]
pub fn month_totals(s: State<AppState>, from: String, to: String) -> Result<Vec<reports::MonthTotal>> {
    with(&s, |c| reports::month_totals(c, &from, &to))
}

#[tauri::command]
pub fn balances(s: State<AppState>, as_of: String) -> Result<std::collections::HashMap<i64, f64>> {
    with(&s, |c| reports::balances(c, &as_of))
}

#[tauri::command]
pub fn ledger_lines(s: State<AppState>, filter: reports::LineFilter) -> Result<Vec<reports::LedgerLine>> {
    with(&s, |c| reports::lines(c, &filter))
}

#[tauri::command]
pub fn ledger_range(s: State<AppState>) -> Result<(Option<String>, Option<String>)> {
    with(&s, |c| Ok(c.query_row("SELECT MIN(date), MAX(date) FROM ledger", [], |r| Ok((r.get(0)?, r.get(1)?)))?))
}

#[tauri::command]
pub fn recurring(s: State<AppState>) -> Result<Vec<reports::Recurring>> {
    with(&s, |c| reports::detect_recurring(c, today()))
}

#[tauri::command]
pub fn forecast(s: State<AppState>, input: reports::ForecastInput) -> Result<reports::Forecast> {
    with(&s, |c| reports::forecast(c, &input, today()))
}

#[tauri::command]
pub fn list_budgets(s: State<AppState>) -> Result<Vec<(i64, String, f64)>> {
    with(&s, |c| {
        let mut st = c.prepare("SELECT account_id, month, amount FROM budgets")?;
        let v = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<std::result::Result<_, _>>()?;
        Ok(v)
    })
}

/// month '*' = every month; amount None removes the budget.
#[tauri::command]
pub fn set_budget(s: State<AppState>, account_id: i64, month: String, amount: Option<f64>) -> Result<()> {
    with(&s, |c| {
        match amount {
            Some(a) => c.execute(
                "INSERT INTO budgets(account_id, month, amount) VALUES (?1,?2,?3) ON CONFLICT DO UPDATE SET amount=excluded.amount",
                params![account_id, month, a],
            )?,
            None => c.execute("DELETE FROM budgets WHERE account_id=?1 AND month=?2", params![account_id, month])?,
        };
        Ok(())
    })
}

#[tauri::command]
pub fn list_plans(s: State<AppState>) -> Result<Vec<reports::Plan>> {
    with(&s, |c| reports::plans(c))
}

#[tauri::command]
pub fn save_plan(s: State<AppState>, p: reports::Plan) -> Result<()> {
    if import::parse_date(&p.start).is_none() || p.name.trim().is_empty() {
        return Err(msg("A plan needs a name and a start date"));
    }
    with(&s, |c| {
        if p.id > 0 {
            c.execute(
                "UPDATE plans SET name=?1, account_id=?2, amount=?3, start=?4, every=?5, until=?6, enabled=?7 WHERE id=?8",
                params![p.name, p.account_id, p.amount, p.start, p.every, p.until, p.enabled, p.id],
            )?;
        } else {
            c.execute(
                "INSERT INTO plans(name, account_id, amount, start, every, until, enabled) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![p.name, p.account_id, p.amount, p.start, p.every, p.until, p.enabled],
            )?;
        }
        Ok(())
    })
}

#[tauri::command]
pub fn delete_plan(s: State<AppState>, id: i64) -> Result<()> {
    with(&s, |c| {
        c.execute("DELETE FROM plans WHERE id=?1", [id])?;
        Ok(())
    })
}

#[tauri::command]
pub fn get_pref(s: State<AppState>, key: String) -> Result<Option<String>> {
    with(&s, |c| db::get_setting(c, &format!("pref.{key}")))
}

#[tauri::command]
pub fn set_pref(s: State<AppState>, key: String, value: String) -> Result<()> {
    with(&s, |c| db::set_setting(c, &format!("pref.{key}"), &value))
}
