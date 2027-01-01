//! Without strict mode a player may write their own and their entities' state bags (docs.fivem.net, State Bags,
//! Policy).

use std::collections::HashSet;

use super::ast::File;
use super::flow::{Entry, PERM};
use super::sinks::{Act, deal};
use super::{At, Hits, finding};
use crate::cfg::{Command, last, truthy};
use crate::{Finding, Severity};

pub fn config(commands: &[Command], out: &mut Vec<Finding>) {
    // Default `inactive`: clients may create any entity.
    let lockdown = last(commands, "sv_entityLockdown");
    if lockdown.is_none_or(|(_, v)| v.eq_ignore_ascii_case("inactive")) {
        out.push(finding("SEC-05", Severity::Medium, "sec05.entity_lockdown", lockdown.map(|(c, _)| c)));
    }
    // Default false: the network owner may change a replicated entity's state bags.
    let strict = last(commands, "sv_stateBagStrictMode");
    if strict.is_none_or(|(_, v)| !truthy(v)) {
        out.push(finding("SEC-05", Severity::Medium, "sec05.state_bags", strict.map(|(c, _)| c)));
    } else {
        out.retain(|f| !matches!(f.detail.as_str(), "sec05.client_state" | "sec05.identity" | "sec05.trusted"));
    }
}

const IDENTITY: &[&str] = &["identifier", "license", "citizenid", "job", "gang", "group", "admin", "isAdmin", "permission", "owner"];

pub fn follow(e: &Entry, hits: &mut Hits) {
    for (i, s) in e.sites.iter().enumerate().filter(|(_, s)| &*s.name == "#state" && s.facts.sender & PERM == 0) {
        let key = s.args[0].str().unwrap_or_default();
        if e.sites[..i].iter().any(|b| &*b.name == "#bag" && b.player == s.player && b.args[0].str() == Some(key)) {
            continue;
        }
        let after = || e.sites[i..].iter();
        let gains = after().any(|s| deal(s).is_some_and(|d| d.act != Act::Pay));
        let identity = IDENTITY.contains(&key);
        if identity && (gains || after().any(|s| s.query.as_deref().is_some_and(|q| q.writes()))) {
            hits.add("SEC-05", Severity::High, true, s, "sec05.identity");
        } else if gains || identity {
            hits.add("SEC-05", if gains { Severity::Medium } else { Severity::Low }, false, s, "sec05.trusted");
        }
    }
}

pub struct State {
    key: String,
    write: bool,
    read: Option<Finding>,
}

pub fn code(file: &File, at: &At, states: &mut Vec<State>) {
    for s in &file.states {
        let read = (!s.write).then(|| Finding { certain: false, ..at.finding("SEC-05", Severity::Low, s.byte, "sec05.client_state") });
        states.push(State { key: s.key.clone(), write: s.write, read });
    }
}

pub fn join(states: Vec<State>, out: &mut Vec<Finding>) {
    let written: HashSet<String> = states.iter().filter(|s| s.write).map(|s| s.key.clone()).collect();
    let mut seen = HashSet::new();
    for s in states {
        if let Some(read) = s.read
            && written.contains(&s.key)
            && seen.insert((read.file.clone(), s.key))
        {
            out.push(read);
        }
    }
}
