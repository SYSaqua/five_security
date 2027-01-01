//! The handler answers on the public game port in plain HTTP without built-in auth (natives_cfx.json,
//! SET_HTTP_HANDLER).

use super::flow::{Entry, Kind, Site};
use super::sinks::deal;
use super::{Hits, sec02};
use crate::Severity::{High, Medium};

pub fn check(e: &Entry, hits: &mut Hits) {
    if e.kind != Kind::Http {
        return;
    }
    let whole = |s: &Site| s.args.iter().any(|a| a.client.keys().any(|p| p.ends_with("#0")));
    if e.sites.iter().any(|s| matches!(&*s.name, "#headers" | "#address" | "GetConvar") || (!s.known && whole(s))) {
        return;
    }
    let acts = |s: &Site| s.player.is_some() || deal(s).is_some() || sec02::admin(s, e.id) || matches!(&*s.name, "load" | "loadstring" | "os.execute" | "io.popen" | "DropPlayer");
    let severity = if e.sites.iter().any(acts) { High } else { Medium };
    hits.place("SEC-08", severity, true, e, "sec08.no_auth");
}
