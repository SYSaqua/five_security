use super::Hits;
use super::flow::{ASKED, Entry, FUNDS, GRADE, JOB, Kind, NEAR, PERM, RECORD, STATE, Site, TAKEN, TIME, V, What, Who};
use super::sec01::{revives, stores_vehicle};
use super::sec12::unchecked;
use super::sinks::{Act, Good, deal};
use crate::Severity::{High, Low, Medium};

const ONCE: &[&str] = &["firstname", "lastname", "dateofbirth", "sex", "height", "pin", "bank_pin", "pincode", "password"];
pub const NEARBY: usize = 2;
const PARKED: &[&str] = &["stored", "state", "parked", "in_garage", "garaged"];

pub fn check(e: &Entry, hits: &mut Hits) {
    let effect = |s: &Site| {
        let talk = |n: &str| ["notif", "message", "msg", "text", "alert", "hud"].iter().any(|k| n.to_ascii_lowercase().contains(k));
        let starts = &*s.name == "TriggerClientEvent" && s.args.first().is_some_and(|a| !a.str().is_some_and(talk));
        starts || deal(s).is_some_and(|d| d.act != Act::Pay || d.player != Who::Own) || s.query.as_deref().is_some_and(|q| q.writes()) || matches!(&*s.name, "[]" | "#store" | "#bag" | "TriggerEvent")
    };
    if matches!(e.kind, Kind::Event | Kind::Callback)
        && !e.sites.iter().any(effect)
        && let Some(s) = e.sites.iter().find(|s| deal(s).is_some())
    {
        hits.add("SEC-09", Low, false, s, "sec09.only_pays");
    }
    let far = |s: &&Site| {
        let on = match &*s.name {
            "TriggerClientEvent" => s.args.get(1).map(|a| a.who()),
            _ => deal(s).filter(|d| d.good != Good::Job).map(|d| d.player),
        };
        s.facts.sender & (PERM | JOB | GRADE | NEAR | ASKED) == PERM | JOB && on.is_some_and(|w| unchecked(s, &w))
    };
    if matches!(e.kind, Kind::Event | Kind::Callback) && let Some(s) = e.sites.iter().find(far) {
        hits.add("SEC-09", Low, false, s, "sec09.far");
    }
    let shown = |i: usize, table: &str, column: &str| e.sites[..i].iter().filter_map(|s| s.query.as_deref()).any(|q| q.shows(table, column));
    if matches!(e.kind, Kind::Event | Kind::Callback) {
        for (i, s) in e.sites.iter().enumerate().filter(|(_, s)| s.facts.sender & (PERM | STATE | RECORD | TIME | FUNDS | TAKEN | NEAR | ASKED) == 0) {
            let Some(q) = s.query.as_deref().filter(|q| q.verb == "UPDATE") else { continue };
            let unread = |c: &str| !shown(i, &q.table, c) && !q.columns.iter().any(|o| o.filter && o.name == c);
            let mut written = q.columns.iter().filter(|c| !c.filter && unread(&c.name));
            if q.own && written.clone().any(|c| ONCE.contains(&c.name.as_str()) && !c.value.deep().is_empty()) {
                hits.add("SEC-09", Medium, false, s, "sec09.setup");
            }
            if q.table.contains("vehicle") && written.any(|c| PARKED.contains(&c.name.as_str()) && (c.value.falsy() || matches!(c.value.what, What::Num(0.0)))) {
                hits.add("SEC-09", Medium, false, s, "sec09.garage");
            }
        }
    }
    let pays = e.sites.iter().any(|s| deal(s).is_some_and(|d| d.act == Act::Pay));
    for s in &e.sites {
        let known = s.facts.sender;
        let own = |w: &Who| *w != Who::Other;
        let unpaid = !pays && known & (FUNDS | TAKEN | TIME | RECORD) == 0;
        let wages = known & (PERM | JOB | GRADE) == PERM | JOB && deal(s).is_some_and(|d| d.good == Good::Money);
        let free = unpaid && (known & PERM == 0 || wages);
        let licence = s.query.as_deref().is_some_and(|q| q.verb == "INSERT" && q.table.contains("licen"));
        let gain = deal(s).filter(|d| d.act == Act::Gain && own(&d.player) && s.method() != "UseItem");
        if !matches!(e.kind, Kind::Item | Kind::Command) && free && (gain.is_some() || licence || stores_vehicle(s)) {
            let worth = gain.is_none_or(|d| d.good != Good::Item);
            hits.add("SEC-09", if worth && known & (STATE | NEAR | JOB) == 0 { High } else { Medium }, false, s, "sec09.reward");
        }
        if e.kind == Kind::Item && !pays && deal(s).is_none() && s.query.as_deref().is_some_and(|q| q.writes()) {
            hits.add("SEC-09", Medium, false, s, "sec09.item");
        }
        if matches!(&*s.name, "SetPlayerRoutingBucket" | "SetEntityRoutingBucket") && known & (PERM | STATE | NEAR | FUNDS) == 0 && s.args.first().is_some_and(|a| a.who() != Who::Other) {
            let chosen = s.args.get(1).is_some_and(|a| matches!(a.what, What::Num(_)) || !a.client.is_empty());
            hits.add("SEC-09", Medium, chosen && e.kind != Kind::Command, s, "sec09.dimension");
        }
        let heals = matches!(&*s.name, "SetPedArmour" | "SetEntityHealth") && s.args.first().is_some_and(|a| own(&a.who()));
        if known & (PERM | FUNDS | TAKEN | TIME | RECORD | STATE) == 0 && (heals || revives(s) == Some(Who::Own)) {
            hits.add("SEC-09", Medium, false, s, "sec09.revive");
        }
        if known & (PERM | TIME | STATE) == 0 && e.kind != Kind::Item && floods(s) {
            hits.add("SEC-09", Low, false, s, "sec09.flood");
        }
        if known & (PERM | TIME) == 0 && s.calls.len() <= NEARBY && matches!(&*s.name, "PerformHttpRequest" | "PerformHttpRequestAwait") {
            hits.add("SEC-09", Medium, false, s, "sec09.request");
        }
    }
}

fn floods(s: &Site) -> bool {
    let others = |a: &V| match &a.what {
        What::Num(n) => *n == -1.0,
        What::Id(w) => *w == Who::Other,
        What::Some => a.client.is_empty() && s.calls.len() <= NEARBY,
        _ => false,
    };
    let sent = || s.args[2..].iter().any(|a| !a.deep().is_empty());
    &*s.name == "TriggerClientEvent" && s.args.get(1).is_some_and(|a| others(a) && (matches!(a.what, What::Num(_)) || sent()))
}
