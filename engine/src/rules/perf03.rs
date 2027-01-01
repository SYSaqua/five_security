//! Limits and costs from fivem master `9ca335d`.

use super::ast::{File, ends};
use super::{At, sec03, tick};
use crate::{Finding, Severity};

pub fn check(file: &File, at: &At, out: &mut Vec<Finding>) {
    let client = at.file.client;
    for l in file.loops.iter().filter(|l| l.endless() && l.every_tick(tick(at.file))) {
        for &(i, _) in l.calls.iter().filter(|&&(_, under_if)| !under_if) {
            let s = &file.sites[i];
            let (severity, key) = match s.callee.as_str() {
                // 50 events/s per player, then dropped, then "Reliable network event overflow." (ServerEventPacketHandler.cpp).
                "TriggerServerEvent" | "TriggerLatentServerEvent" if client => (Severity::High, "perf03.server_event"),
                // 75 writes/s per player, then a kick; each write fires every change handler (StateBagPacketHandler.cpp,
                // StateBagComponent.cpp:208-272).
                c if client && ends(c, "state.set") && s.literal(2) == Some("true") => (Severity::Medium, "perf03.state"),
                // Two msgpack encodes and decodes and a coroutine per call (scheduler.lua:482-566).
                c if c.starts_with("exports.") && !sec03::query(c) => (Severity::Low, "perf03.export"),
                // A new table of every entity or player per call (GetGamePool.md, scheduler.lua:358-367).
                "GetGamePool" | "GetPlayers" => (Severity::Low, "perf03.pool"),
                // A JSON encode per call (scheduler.lua:805-809).
                "SendNUIMessage" | "SendNuiMessage" if client => (Severity::Info, "perf03.nui"),
                _ => continue,
            };
            out.push(at.finding("PERF-03", severity, s.byte, key));
        }
    }
}
