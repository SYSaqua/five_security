//! Callees from oxmysql 2.7.7 (`lib/MySQL.lua`, `dist/build.js`), which also answers to mysql-async and ghmattimysql.

use super::ast::{File, Site};
use super::flow::{self, Entry, LISTED, NUMBER, OWNED, PLAIN, What};
use super::sql::Column;
use super::{At, Hits};
use crate::{Finding, Severity};

const METHODS: &[&str] = &["query", "single", "scalar", "update", "insert", "prepare", "rawExecute", "execute", "fetch", "transaction"];
const ALIASES: &[&str] = &["fetchAll", "fetchScalar", "fetchSingle", "insert", "execute", "transaction", "prepare"];
/// fivem-mysql-async `c5fa317` (`lib/MySQL.lua`), oxmysql `29dd142` (`src/compatibility/mysql-async.ts`).
const EXPORTS: &[&str] = &["mysql_execute", "mysql_fetch_all", "mysql_fetch_scalar", "mysql_insert", "mysql_transaction"];

pub fn check(file: &File, at: &At, out: &mut Vec<Finding>) {
    for s in &file.sites {
        out.extend(match glued(s) {
            Some(true) => Some(at.finding("SEC-03", Severity::High, s.byte, "sec03.client")),
            Some(false) => Some(Finding { certain: false, ..at.finding("SEC-03", Severity::Low, s.byte, "sec03.concat") }),
            None => None,
        });
    }
}

pub fn follow(e: &Entry, hits: &mut Hits) {
    for s in e.sites.iter().filter(|s: &&flow::Site| s.query.is_some()) {
        // `WHERE code = ?` with a table instead of a text: older mysql2 writes the table's fields into the query.
        let secret = |c: &Column| c.filter && ["code", "token", "transaction", "voucher", "password", "pin"].iter().any(|k| c.name.contains(k));
        let open = |c: &Column| c.value.client.iter().any(|(p, b)| s.known(p, *b) & (PLAIN | NUMBER | LISTED | OWNED) == 0);
        if s.query.as_deref().is_some_and(|q| q.columns.iter().any(|c| secret(c) && !c.value.glued && open(c))) {
            hits.add("SEC-03", Severity::Medium, false, s, "sec03.type");
        }
        let Some(text) = s.args.first().filter(|a| a.glued) else { continue };
        let client = text.client.iter().any(|(p, b)| s.known(p, *b) & (LISTED | NUMBER) == 0);
        if client || matches!(text.what, What::PlayerName) {
            hits.add("SEC-03", Severity::High, true, s, "sec03.client");
        }
    }
}

fn glued(s: &Site) -> Option<bool> {
    s.args.first().filter(|_| query(&s.callee))?.glued
}

pub(super) fn query(callee: &str) -> bool {
    match callee.split('.').collect::<Vec<_>>().as_slice() {
        ["MySQL", m] | ["MySQL", m, "await"] => METHODS.contains(m),
        ["MySQL", "Async" | "Sync", m] => ALIASES.contains(m),
        ["exports", "oxmysql" | "ghmattimysql" | "mysql-async", m] => {
            EXPORTS.contains(m) || METHODS.contains(&m.strip_suffix("_async").or_else(|| m.strip_suffix("Sync")).unwrap_or(m))
        }
        _ => false,
    }
}
