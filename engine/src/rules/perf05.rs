use std::collections::BTreeSet;

use super::At;
use super::ast::File;
use crate::{Finding, Severity};

pub fn check(file: &File, at: &At, out: &mut Vec<Finding>) {
    let in_loops: BTreeSet<usize> = file.loops.iter().flat_map(|l| l.calls.iter().map(|&(i, _)| i)).collect();
    for s in in_loops.into_iter().map(|i| &file.sites[i]) {
        let key = match s.callee.as_str() {
            // "For performance reasons, usage of PLAYER_PED_ID is recommended" (GetPlayerPed.md); the server's
            // GetPlayerPed(src) is another native.
            "GetPlayerPed" if at.file.client && s.literal(0) == Some("-1") => "perf05.player_ped",
            // "language faster equivalent: #(a - b)" (GetDistanceBetweenCoords.md).
            "GetDistanceBetweenCoords" => "perf05.distance",
            // A backtick hash is computed at compile time, "with zero runtime overhead" (docs.fivem.net, Lua runtime);
            // it takes a literal only.
            "GetHashKey" if s.literal(0).is_some() => "perf05.hash",
            _ => continue,
        };
        out.push(at.finding("PERF-05", Severity::Info, s.byte, key));
    }
}
