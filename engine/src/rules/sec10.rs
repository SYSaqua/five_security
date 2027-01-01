use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

use super::At;
use crate::{Finding, Severity};

pub(crate) static SECRET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        // Unicode `\w` makes the automaton too big.
        r"(?-u)https?://(?:(?:canary|ptb)\.)?discord(?:app)?\.com/api/(?:v\d+/)?webhooks/\d{17,20}/[\w-]{60,}",
        r"|\b[MNO][\w-]{23,25}\.[\w-]{6}\.[\w-]{27,38}\b",
        r"|\bgh[pousr]_[A-Za-z0-9]{36}\b|\bgithub_pat_\w{60,}",
        r"|\bsk-ant-[\w-]{20,}|\bsk_live_[A-Za-z0-9]{24,}|\bAIza[\w-]{35}\b|\bAKIA[A-Z0-9]{16}\b",
        r"|\bmysql://[\w.-]+:[\w!#$%&*+.,:;=?^~-]+@[\w.-]+",
    ))
    .unwrap()
});

pub(crate) static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(?:(?:api|vpn|secret|private|access|auth|encryption|licen[sc]e)[_-]?key|token|secret|password)["'\]]*\s*[=:]\s*["']([a-z0-9+/=_-]{24,128})["']"#).unwrap()
});

fn random(value: &str) -> bool {
    let turns = value.as_bytes().windows(2).filter(|w| w[0].is_ascii_alphabetic() && w[1].is_ascii_digit() || w[0].is_ascii_digit() && w[1].is_ascii_alphabetic()).count();
    turns >= 4 && value.bytes().collect::<HashSet<_>>().len() >= 12
}

fn example(secret: &str) -> bool {
    let secret = secret.to_ascii_lowercase();
    let Some((login, host)) = secret.strip_prefix("mysql://").and_then(|s| s.rsplit_once('@')) else { return false };
    let nowhere = ["localhost", "127.0.0.1", "host", "hostname", "ip"].contains(&host) || host.starts_with("example.") || host.starts_with("your");
    nowhere && login.split_once(':').is_some_and(|(_, word)| {
        ["pass", "password", "passwort", "pw", "pwd", "changeme"].contains(&word) || word.starts_with("your") || word.bytes().all(|b| matches!(b, b'*' | b'x' | b'.'))
    })
}

pub(super) fn check(at: &At, out: &mut Vec<Finding>) {
    let mut seen = HashSet::new();
    for m in SECRET.find_iter(at.source).filter(|m| !example(m.as_str())).filter(|m| at.file.client || seen.insert(m.as_str())) {
        if at.file.client {
            let key = match m.as_str() {
                s if s.contains("/webhooks/") => "sec10.webhook",
                s if s.starts_with("mysql:") => "sec10.database",
                _ => "sec10.token",
            };
            out.push(at.finding("SEC-10", Severity::High, m.start(), key));
        } else {
            out.push(Finding { certain: false, ..at.finding("SEC-10", Severity::Low, m.start(), "sec10.server") });
        }
    }
    let known: Vec<_> = SECRET.find_iter(at.source).map(|m| m.range()).collect();
    for m in NAMED.captures_iter(at.source).filter_map(|c| c.get(1)) {
        if random(m.as_str()) && !known.iter().any(|r| r.contains(&m.start())) && seen.insert(m.as_str()) {
            let (severity, key) = if at.file.client { (Severity::Medium, "sec10.named") } else { (Severity::Low, "sec10.server") };
            out.push(Finding { certain: false, ..at.finding("SEC-10", severity, m.start(), key) });
        }
    }
}

pub fn secret(value: &str) -> bool {
    SECRET.is_match(value)
}
