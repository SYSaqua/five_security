use super::Hits;
use super::flow::{ABSENT, ASKED, Entry, FUNDS, Kind, LOCK, PERM, RECORD, STATE, Site, TAKEN, What, Who};
use super::sec01::stores_vehicle;
use super::sec09::NEARBY;
use super::sinks::{Act, Good, deal};
use super::sql::Query;
use crate::Severity::{High, Low, Medium};

pub fn check(e: &Entry, hits: &mut Hits) {
    if let Some(s) = e.sites.iter().find(|s| &*s.name == "#source") {
        hits.add("SEC-13", Low, true, s, "sec13.source");
    }
    let gains = |s: &Site| deal(s).is_some_and(|d| d.act == Act::Gain) || stores_vehicle(s) || s.query.as_deref().is_some_and(|q| q.writes());
    let given = e.sites.iter().any(gains);
    let asked = |before: &[Site], w: &Query| before.iter().filter_map(|s| s.query.as_deref()).any(|q| q.verb == "SELECT" && q.table == w.table && w.changes.iter().any(|c| q.asks.contains(c) || q.reads.contains(c)));
    for (i, s) in e.sites.iter().enumerate() {
        let known = s.facts.sender;
        if let Some(new) = s.query.as_deref().filter(|q| q.verb == "INSERT" && !q.upsert && !q.ignore && known & (ABSENT | STATE | PERM) == ABSENT) {
            let looked = |q: &Query| q.verb == "SELECT" && q.table == new.table && q.waits < s.waits && new.columns.iter().any(|c| q.asks.contains(&c.name));
            if matches!(e.kind, Kind::Event | Kind::Callback) && e.sites[..i].iter().filter_map(|p| p.query.as_deref()).any(looked) {
                hits.add("SEC-13", Low, false, s, "sec13.twice");
            }
        }
        let Some(d) = deal(s) else { continue };
        let paid = || e.sites[..i].iter().any(|p| p.facts.sender & FUNDS != 0 && p.waits <= p.facts.funds_at && deal(p).is_some_and(|d| d.act == Act::Pay && d.good != Good::Item && d.player == Who::Own));
        let gain = |s: &Site| deal(s).is_some_and(|d| d.act == Act::Gain);
        let (mut before, mut after) = (e.sites[..i].iter().filter(|s| gain(s)), e.sites[i + 1..].iter().filter(|s| gains(s)).peekable());
        let taken = before.next().is_none() && after.peek().is_some() && after.all(|s| s.facts.sender & TAKEN != 0);
        if d.act == Act::Pay && d.player == Who::Own && given && !taken && known & FUNDS != 0 && known & TAKEN == 0 && s.waits > s.facts.funds_at {
            hits.add("SEC-13", High, !paid(), s, "sec13.stale_funds");
        }
        // `removeInventoryItem` of a missing item does nothing.
        let gone = |p: &Site| e.kind != Kind::Item || p.waits > 0;
        let taken = || e.sites[..i].iter().any(|p| gone(p) && deal(p).is_some_and(|d| d.act == Act::Pay && d.good == Good::Item && d.player == Who::Own && p.turns.is_empty()));
        if d.act == Act::Gain && known & (FUNDS | TAKEN | ASKED | PERM | STATE) == 0 && s.waits > 0 && taken() {
            hits.add("SEC-13", High, true, s, "sec13.unpaid");
        }
        let cleared = || e.sites[..i].iter().any(|c| &*c.name == "[]" && c.args[0].is_own() && c.args[1].falsy() && c.waits > s.facts.state_at);
        if d.act == Act::Gain && known & STATE != 0 && known & (RECORD | LOCK) == 0 && s.waits > s.facts.state_at && cleared() {
            hits.add("SEC-13", High, false, s, "sec13.late_lock");
        }
        if d.act == Act::Pay && d.player == Who::Own && known & RECORD == 0 {
            let read = |w: &Query| {
                let mut reads = e.sites[..i].iter().filter_map(|s| s.query.as_deref()).filter(|q| q.verb == "SELECT" && q.table == w.table && !q.own).peekable();
                reads.peek().is_some() && (w.verb != "UPDATE" || reads.any(|q| q.star) || asked(&e.sites[..i], w))
            };
            if e.sites[i + 1..].iter().filter_map(|s| s.query.as_deref()).any(|q| matches!(q.verb.as_str(), "INSERT" | "REPLACE" | "UPDATE") && !q.own && read(q)) {
                hits.add("SEC-13", Medium, false, s, "sec13.claim");
            }
        }
        if d.act != Act::Gain || known & (RECORD | TAKEN) != 0 {
            continue;
        }
        let read = |t: &str| e.sites[..i].iter().filter_map(|s| s.query.as_deref()).any(|q| q.verb == "SELECT" && q.table == t && q.waits < s.waits);
        let write = |s: &Site| s.query.as_deref().is_some_and(|q| (q.verb == "DELETE" || q.verb == "UPDATE" && marks(q)) && read(&q.table));
        let sure = |w: &Site| w.query.as_deref().is_some_and(|q| q.verb == "DELETE" || asked(&e.sites[..i], q));
        let mut before = e.sites[..i].iter().filter(|w| write(w) && w.waits < s.waits && (w.calls.len() <= NEARBY || sure(w) && known & STATE == 0)).peekable();
        if before.peek().is_some() {
            let sure = before.any(sure);
            hits.add("SEC-13", High, sure && known & STATE == 0, s, "sec13.redeem");
        } else if known & STATE == 0 && e.sites[i + 1..].iter().any(write) {
            hits.add("SEC-13", Medium, false, s, "sec13.claim");
        }
    }
}

fn marks(q: &Query) -> bool {
    !q.changes.is_empty() || q.columns.iter().any(|c| !c.filter && (c.value.db.is_some() || matches!(c.value.what, What::Num(_) | What::Str(_) | What::Bool(_) | What::Nil)))
}
