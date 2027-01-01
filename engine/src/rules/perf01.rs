//! "Doing a while true do loop without a Wait will crash the clients game" (docs.fivem.net, Citizen.Wait); on the
//! server svMain hangs (fivem `ServerWatchdog.cpp`).

use super::At;
use super::ast::File;
use crate::{Finding, Severity};

pub fn check(file: &File, at: &At, out: &mut Vec<Finding>) {
    for l in file.loops.iter().filter(|l| !l.each) {
        let methods: Vec<&str> = l.calls.iter().map(|&(i, _)| file.sites[i].method()).collect();
        if methods.iter().any(|m| polls(m)) && methods.iter().all(|m| polls(m) || m.starts_with("Request") || m.starts_with("NetworkRequest")) {
            out.push(at.finding("PERF-01", Severity::High, l.byte, "perf01.busy"));
        }
    }
}

/// State that only the game changes between ticks (natives repo, `c00e0ed`).
fn polls(method: &str) -> bool {
    method.contains("Loaded") || method.starts_with("IsScreenFad") || method.starts_with("NetworkHasControlOf")
}
