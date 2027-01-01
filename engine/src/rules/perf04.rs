use super::ast::File;
use super::{At, SERVER_TICK, sec03};
use crate::{Finding, Severity};

pub fn check(file: &File, at: &At, out: &mut Vec<Finding>) {
    if !at.file.server {
        return;
    }
    for l in &file.loops {
        let (severity, key) = if l.endless() && l.every_tick(SERVER_TICK) {
            (Severity::Medium, "perf04.tick")
        } else if l.each && !l.fixed && !l.exits {
            (Severity::Low, "perf04.loop")
        } else {
            continue;
        };
        for &(i, _) in l.calls.iter().filter(|&&(i, _)| sec03::query(&file.sites[i].callee)) {
            out.push(at.finding("PERF-04", severity, file.sites[i].byte, key));
        }
    }
}
