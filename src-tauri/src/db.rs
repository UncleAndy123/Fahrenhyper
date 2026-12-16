//! Local app database (SQLite, stored in the OS app-data folder). Holds imported bank
//! lines, learned rules, budgets, plans and a read-only cache of the Fahrenheit ledger.

use crate::error::Result;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);

-- Read-only mirror of Fahrenheit's chart of accounts.
CREATE TABLE IF NOT EXISTS accounts (
  id INTEGER PRIMARY KEY, number TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT '', parent INTEGER NOT NULL DEFAULT -1, inst_number TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS classes (id INTEGER PRIMARY KEY, name TEXT NOT NULL);

-- A bank/card CSV source bound to a Fahrenheit asset or liability account.
CREATE TABLE IF NOT EXISTS profiles (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, account_id INTEGER, card_hint TEXT NOT NULL DEFAULT '',
  invert_sign INTEGER NOT NULL DEFAULT 0, is_cash INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS imports (
  id INTEGER PRIMARY KEY, profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  file_name TEXT NOT NULL, imported_at TEXT NOT NULL, date_from TEXT, date_to TEXT,
  rows_total INTEGER NOT NULL, rows_new INTEGER NOT NULL, rows_dup INTEGER NOT NULL
);

-- End-of-day balances reported by the bank (e.g. ENB "Daily Ledger Bal" rows).
CREATE TABLE IF NOT EXISTS bank_balances (
  profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE, date TEXT NOT NULL,
  balance REAL NOT NULL, PRIMARY KEY (profile_id, date)
);

-- status: pending -> approved -> posted   (or ignored / error)
-- kind:   expense | income | transfer | journal
CREATE TABLE IF NOT EXISTS txns (
  id INTEGER PRIMARY KEY, profile_id INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  import_id INTEGER REFERENCES imports(id) ON DELETE SET NULL, fingerprint TEXT NOT NULL UNIQUE,
  date TEXT NOT NULL, amount REAL NOT NULL, raw_desc TEXT NOT NULL, ref TEXT NOT NULL DEFAULT '',
  bank_category TEXT NOT NULL DEFAULT '', payee TEXT NOT NULL DEFAULT '', payee_key TEXT NOT NULL DEFAULT '',
  memo TEXT NOT NULL DEFAULT '', kind TEXT NOT NULL, status TEXT NOT NULL DEFAULT 'pending',
  class_id INTEGER, guess_source TEXT NOT NULL DEFAULT '', confidence REAL NOT NULL DEFAULT 0,
  note TEXT NOT NULL DEFAULT '', error TEXT NOT NULL DEFAULT '', allow_dup INTEGER NOT NULL DEFAULT 0,
  posted_table INTEGER, posted_id INTEGER, posted_at TEXT
);
CREATE INDEX IF NOT EXISTS txns_status ON txns(status, date);

-- Counter-account lines; amounts are positive and sum to |txn.amount|.
CREATE TABLE IF NOT EXISTS splits (
  id INTEGER PRIMARY KEY, txn_id INTEGER NOT NULL REFERENCES txns(id) ON DELETE CASCADE,
  account_id INTEGER, amount REAL NOT NULL, memo TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS splits_txn ON splits(txn_id);

-- match: payee (learned token match) | contains | regex
CREATE TABLE IF NOT EXISTS rules (
  id INTEGER PRIMARY KEY, match TEXT NOT NULL, pattern TEXT NOT NULL, account_id INTEGER,
  kind TEXT, payee_name TEXT NOT NULL DEFAULT '', class_id INTEGER, priority INTEGER NOT NULL DEFAULT 0,
  learned INTEGER NOT NULL DEFAULT 1, hits INTEGER NOT NULL DEFAULT 0, updated_at TEXT NOT NULL,
  UNIQUE (match, pattern)
);

CREATE TABLE IF NOT EXISTS category_map (
  bank_category TEXT NOT NULL, account_id INTEGER NOT NULL, hits INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (bank_category, account_id)
);

-- Double-entry lines mirrored from Fahrenheit: amount > 0 = debit, < 0 = credit.
CREATE TABLE IF NOT EXISTS ledger (
  src_table INTEGER NOT NULL, src_id INTEGER NOT NULL, line INTEGER NOT NULL, date TEXT NOT NULL,
  account_id INTEGER NOT NULL, amount REAL NOT NULL, payee TEXT NOT NULL DEFAULT '', memo TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (src_table, src_id, line)
);
CREATE INDEX IF NOT EXISTS ledger_acct ON ledger(account_id, date);
CREATE INDEX IF NOT EXISTS ledger_date ON ledger(date);

-- month = 'YYYY-MM' override or '*' for the standing monthly budget.
CREATE TABLE IF NOT EXISTS budgets (
  account_id INTEGER NOT NULL, month TEXT NOT NULL, amount REAL NOT NULL, PRIMARY KEY (account_id, month)
);

-- every: once | weekly | biweekly | monthly | quarterly | yearly ; amount signed (cash in > 0)
CREATE TABLE IF NOT EXISTS plans (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, account_id INTEGER, amount REAL NOT NULL,
  start TEXT NOT NULL, every TEXT NOT NULL, until TEXT, enabled INTEGER NOT NULL DEFAULT 1
);
"#;

pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    init(&conn)?;
    Ok(conn)
}

pub fn init(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA)?;
    Ok(())
}

pub fn get_setting(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
        .optional()?)
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO settings(key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

pub fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

#[cfg(test)]
pub fn memory() -> Connection {
    let c = Connection::open_in_memory().unwrap();
    init(&c).unwrap();
    c
}
