//! Minimal client for Fahrenheit's local JSON API (Server > Start API Server).
//!
//! Security: only loopback URLs are accepted, the HTTP client is built without TLS
//! and without proxy support, and every session is tied to an expected company name
//! that is verified before any read or write.

use crate::error::{msg, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

/// Fahrenheit table ids (pxttblN) used by this app.
pub mod t {
    pub const CHART: u32 = 11;
    pub const CHECKS: u32 = 28;
    pub const TRANSFERS: u32 = 29;
    pub const CHECK_SPLITS: u32 = 30;
    pub const PAY_CARD: u32 = 34;
    pub const LOANS: u32 = 35;
    pub const DEPOSITS: u32 = 45;
    pub const DEPOSIT_LI: u32 = 46;
    pub const RECV_CHECKS: u32 = 48;
    pub const RECV_SPLITS: u32 = 49;
    pub const JOURNAL: u32 = 50;
    pub const JOURNAL_LI: u32 = 51;
    pub const CLASSES: u32 = 60;
    pub const COMPANY: u32 = 70;
}

/// Relationship ids (from the API docs) linking headers to their lines.
pub mod rel {
    pub const CHECK_SPLITS: u32 = 37;
    pub const RECV_SPLITS: u32 = 63;
    pub const JOURNAL_LI: u32 = 67;
    pub const DEPOSIT_LI: u32 = 60;
}

const FIELD_COMPANY_NAME: u32 = 420;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    #[serde(rename = "fieldName")]
    pub name: String,
    #[serde(rename = "fieldID")]
    pub id: u32,
    pub value: String,
}

/// A record keyed by field id.
#[derive(Debug, Clone, Default)]
pub struct Record(pub HashMap<u32, String>);

impl Record {
    pub fn id(&self) -> Option<i64> {
        self.int(0)
    }
    pub fn str(&self, f: u32) -> &str {
        self.0.get(&f).map(String::as_str).unwrap_or("")
    }
    pub fn int(&self, f: u32) -> Option<i64> {
        self.str(f).trim().parse().ok()
    }
    pub fn num(&self, f: u32) -> f64 {
        parse_money(self.str(f))
    }
}

pub fn parse_money(s: &str) -> f64 {
    let s = s.trim();
    let neg = s.starts_with('(') && s.ends_with(')');
    let clean: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
    let v: f64 = clean.parse().unwrap_or(0.0);
    if neg { -v.abs() } else { v }
}

/// Accepts only http://localhost, http://127.0.0.1 or http://[::1] with an optional port.
pub fn validate_loopback(url: &str) -> Result<String> {
    let base = url.trim().trim_end_matches('/');
    let rest = base
        .strip_prefix("http://")
        .ok_or_else(|| msg("Only http:// loopback addresses are allowed (no HTTPS, no remote hosts)."))?;
    if rest.contains('/') || rest.contains('@') || rest.contains('?') || rest.contains('#') {
        return Err(msg("The API address must be just host and port, e.g. http://localhost:8088"));
    }
    let (host, port) = match rest.strip_prefix('[') {
        Some(v6) => {
            let (h, p) = v6.split_once(']').ok_or_else(|| msg("Malformed IPv6 address"))?;
            (h, p.strip_prefix(':').unwrap_or(""))
        }
        None => rest.split_once(':').unwrap_or((rest, "")),
    };
    let host_ok = matches!(host.to_ascii_lowercase().as_str(), "localhost" | "127.0.0.1" | "::1");
    if !host_ok {
        return Err(msg(format!("Refusing non-local host '{host}'. Fahrenhyper never connects to the internet.")));
    }
    if !port.is_empty() && port.parse::<u16>().is_err() {
        return Err(msg("Invalid port"));
    }
    Ok(base.to_string())
}

pub struct Client {
    base: String,
    agent: ureq::Agent,
}

impl Client {
    /// Connects and verifies that the open books belong to `expected_company`.
    pub fn connect(base: &str, expected_company: &str) -> Result<Self> {
        let base = validate_loopback(base)?;
        if expected_company.trim().is_empty() {
            return Err(msg("Set the expected company name in Settings before connecting."));
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .proxy(None)
            .http_status_as_error(false)
            .build()
            .into();
        let c = Client { base, agent };
        c.verify_company(expected_company)?;
        Ok(c)
    }

    fn read(&self, mut resp: ureq::http::Response<ureq::Body>) -> Result<String> {
        let body = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| msg(format!("Fahrenheit API read failed: {e}")))?;
        let body = body.trim().to_string();
        if let Some(rest) = body.strip_prefix("ERROR") {
            return Err(msg(format!("Fahrenheit: {}", rest.trim())));
        }
        Ok(body)
    }

    fn get(&self, path: &str) -> Result<String> {
        let resp = self
            .agent
            .get(format!("{}{}", self.base, path))
            .call()
            .map_err(|e| msg(format!("Cannot reach Fahrenheit API at {} ({e}). Is Server > Start API Server running?", self.base)))?;
        self.read(resp)
    }

    fn post(&self, path: &str, data: &str) -> Result<String> {
        let resp = self
            .agent
            .post(format!("{}{}", self.base, path))
            .send_form([("data", data)])
            .map_err(|e| msg(format!("Cannot reach Fahrenheit API at {} ({e})", self.base)))?;
        self.read(resp)
    }

    fn crit(fields: &[(u32, &str)]) -> String {
        let v: Vec<serde_json::Value> = fields
            .iter()
            .map(|(id, val)| serde_json::json!({"fieldName": "", "fieldID": id, "value": val}))
            .collect();
        serde_json::Value::Array(v).to_string()
    }

    fn ids(body: &str) -> Result<Vec<i64>> {
        if body.is_empty() {
            return Ok(vec![]);
        }
        serde_json::from_str(body).map_err(|e| msg(format!("Unexpected search response: {e}")))
    }

    fn record(body: &str) -> Result<Record> {
        let fields: Vec<Field> =
            serde_json::from_str(body).map_err(|e| msg(format!("Unexpected record response: {e}")))?;
        Ok(Record(fields.into_iter().map(|f| (f.id, f.value)).collect()))
    }

    /// Two searches: the expected name must match exactly one record and a nonsense
    /// name must match none (proves the filter is honoured rather than ignored).
    pub fn verify_company(&self, expected: &str) -> Result<()> {
        let hit = Self::ids(&self.post(&format!("/search/{}", t::COMPANY), &Self::crit(&[(FIELD_COMPANY_NAME, expected)]))?)?;
        let miss = Self::ids(&self.post(
            &format!("/search/{}", t::COMPANY),
            &Self::crit(&[(FIELD_COMPANY_NAME, "~fahrenhyper-guard-no-such-company~")]),
        )?)?;
        if hit.len() != 1 || !miss.is_empty() {
            return Err(msg(format!(
                "Safety stop: the books open in Fahrenheit are not '{expected}'. Nothing was read or written."
            )));
        }
        Ok(())
    }

    pub fn search(&self, table: u32, crit: &[(u32, &str)]) -> Result<Vec<i64>> {
        Self::ids(&self.post(&format!("/search/{table}"), &Self::crit(crit))?)
    }

    pub fn get_record(&self, table: u32, id: i64) -> Result<Record> {
        Self::record(&self.get(&format!("/get/{table}/{id}"))?)
    }

    pub fn related(&self, table: u32, id: i64, relationship: u32) -> Result<Vec<i64>> {
        Self::ids(&self.get(&format!("/getrelated/{table}/{id}/{relationship}"))?)
    }

    /// Creates a new record with Fahrenheit's defaults and returns it (including its id).
    pub fn new_record(&self, table: u32) -> Result<Record> {
        Self::record(&self.get(&format!("/new/{table}"))?)
    }

    /// Saves only the given fields so Fahrenheit's autofill logic still runs.
    pub fn save(&self, table: u32, id: i64, fields: &[(u32, String)]) -> Result<Record> {
        let v: Vec<serde_json::Value> = fields
            .iter()
            .map(|(fid, val)| serde_json::json!({"fieldName": "", "fieldID": fid, "value": val}))
            .collect();
        Self::record(&self.post(&format!("/save/{table}/{id}"), &serde_json::Value::Array(v).to_string())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_only() {
        assert!(validate_loopback("http://localhost:8088").is_ok());
        assert!(validate_loopback("http://127.0.0.1:8088/").is_ok());
        assert!(validate_loopback("http://[::1]:8088").is_ok());
        assert!(validate_loopback("https://localhost:8088").is_err());
        assert!(validate_loopback("http://example.com").is_err());
        assert!(validate_loopback("http://localhost.evil.com:80").is_err());
        assert!(validate_loopback("http://user@evil.com").is_err());
        assert!(validate_loopback("http://192.168.1.5:8088").is_err());
        assert!(validate_loopback("http://localhost:8088/x").is_err());
    }

    #[test]
    fn money() {
        assert_eq!(parse_money("1,234.50"), 1234.5);
        assert_eq!(parse_money("($12.00)"), -12.0);
        assert_eq!(parse_money("-3"), -3.0);
        assert_eq!(parse_money(""), 0.0);
    }
}
