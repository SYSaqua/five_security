use super::Hits;
use super::flow::{Entry, JOB, Kind, PERM, V, What, Who};
use crate::Severity::Low;

pub fn check(e: &Entry, hits: &mut Hits) {
    if !matches!(e.kind, Kind::Event | Kind::Callback) {
        return;
    }
    let whole = |v: &V| v.grown() || v.db.as_deref().is_some_and(|q| q.star && !q.columns.iter().any(|c| c.filter));
    let crowd = |a: &V| matches!(a.what, What::Num(-1.0)) || a.client.is_empty() && matches!(a.what, What::Some | What::Id(Who::Other));
    for s in e.sites.iter().filter(|s| s.facts.sender & (PERM | JOB) != PERM && &*s.name == "TriggerClientEvent" && s.args.get(1).is_some_and(crowd)) {
        if s.args[2..].iter().any(whole) {
            hits.add("PERF-07", Low, false, s, "perf07.whole_list");
        }
    }
}
