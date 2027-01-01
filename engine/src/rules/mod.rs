mod ast;
mod flow;
pub mod hidden;
mod ir;
mod js;
mod perf01;
mod perf02;
mod perf03;
mod perf04;
mod perf05;
mod perf06;
mod sec01;
mod sec02;
mod sec03;
mod sec04;
mod sec05;
mod sec06;
mod sec07;
mod sec08;
mod sec09;
pub(crate) mod sec10;
mod sec12;
mod sec13;
pub(crate) mod sinks;
mod sql;
mod perf07;
pub(crate) mod perf08;
mod turns;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub use sec05::State;

use crate::cfg::Command;
use crate::{Finding, Place, Resource, Severity, SourceFile, UNANALYZABLE};

/// A wait below this many ms returns on the next tick: one frame at 60 FPS on the client ("Wait(5), Wait(10), etc
/// will cause ticks to be missed", docs.fivem.net, Citizen.Wait), one 50 ms svMain tick on the server (fivem
/// `GameServer.cpp:204`).
const FRAME: f64 = 16.0;
const SERVER_TICK: f64 = 50.0;

fn tick(file: &SourceFile) -> f64 {
    if file.client { FRAME } else { SERVER_TICK }
}

pub fn scanned(file: &SourceFile) -> bool {
    matches!(ext(&file.path).as_str(), "lua" | "js" | "mjs" | "cjs" | "html" | "htm" | "json" | "cfg" | "svg")
        || hidden::runs_as(file, ".lua")
        || hidden::runs_as(file, ".js")
}

fn ext(path: &str) -> String {
    Path::new(path).extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}

pub fn config(commands: &[Command], resources: &[Resource], findings: &mut Vec<Finding>) {
    sec05::config(commands, findings);
    sec06::check(commands, resources, findings);
}

pub fn lua(r: &Resource, file: &SourceFile, source: &str, tree: &full_moon::ast::Ast, out: &mut Vec<Finding>, states: &mut Vec<State>) {
    let at = At { resource: &r.name, file, source };
    let read = ast::File::read(tree, file.server, file.client);
    let mut found = Vec::new();
    sec02::code(&read, &at, &mut found);
    sec03::check(&read, &at, &mut found);
    sec04::lua(&read, &at, &mut found);
    perf01::check(&read, &at, &mut found);
    perf02::check(&read, &at, &mut found);
    perf03::check(&read, &at, &mut found);
    perf04::check(&read, &at, &mut found);
    perf05::check(&read, &at, &mut found);
    if r.oal {
        perf08::check(tree, &read.functions, &at, &mut found);
    }
    sec05::code(&read, &at, states);
    found.sort_by(|a, b| (a.rule, a.line).cmp(&(b.rule, b.line)).then((b.certain, b.severity).cmp(&(a.certain, a.severity))));
    found.dedup_by(|a, b| a.rule == b.rule && a.line == b.line);
    out.extend(found);
}

pub struct Source {
    pub file: usize,
    text: String,
    body: Vec<ir::S>,
}

impl Source {
    pub fn new(file: usize, text: String, tree: &full_moon::ast::Ast) -> Source {
        Source { file, text, body: ir::lower(tree) }
    }
}

pub fn loaded(r: &Resource, sources: Vec<Source>, out: &mut Vec<Finding>) {
    let ats = places(r, &sources);
    let flow = flow::walk(&r.name, None, sources.iter().map(|s| (s.file, &*r.files[s.file].path, &s.body[..])).collect());
    backdoors(&ats, &flow, out);
    limits(&ats, flow.cut, out);
}

fn places<'a>(r: &'a Resource, sources: &'a [Source]) -> HashMap<usize, At<'a>> {
    sources.iter().map(|s| (s.file, At { resource: &r.name, file: &r.files[s.file], source: &s.text })).collect()
}

fn backdoors(ats: &HashMap<usize, At>, flow: &flow::Flow, out: &mut Vec<Finding>) {
    for (&(file, byte), &(certain, severity, key)) in &flow.backdoors {
        let f = Finding { certain, ..ats[&file].finding("SEC-04", severity, byte, key) };
        let same = |o: &Finding| (o.rule, &o.resource, &o.file, o.line) == (f.rule, &f.resource, &f.file, f.line);
        if !out.iter().any(|o| same(o) && (o.certain, o.severity) > (f.certain, f.severity)) {
            out.retain(|o| !same(o));
            out.push(f);
        }
    }
}

fn limits(ats: &HashMap<usize, At>, cuts: impl IntoIterator<Item = (usize, usize)>, out: &mut Vec<Finding>) {
    out.extend(cuts.into_iter().map(|(file, byte)| Finding { rule: UNANALYZABLE, ..ats[&file].finding(UNANALYZABLE, Severity::Info, byte, "flow.limit") }));
}

pub fn follow(r: &Resource, mut sources: Vec<Source>, out: &mut Vec<Finding>) {
    sources.sort_by_key(|s| !(r.files[s.file].client && r.files[s.file].server));
    let ats = places(r, &sources);
    let side = |client: bool| -> Vec<(usize, &[ir::S])> {
        sources.iter().filter(|s| if client { r.files[s.file].client } else { r.files[s.file].server }).map(|s| (s.file, &s.body[..])).collect()
    };
    let walk = |client: bool| flow::walk(&r.name, Some(client), side(client).into_iter().map(|(file, body)| (file, &*r.files[file].path, body)).collect());
    let (flow, client) = (walk(false), walk(true));
    let made_up = |s: &&flow::Site| &*s.name == "[]" && s.facts.sender & flow::PERM == 0 && !s.args[1].falsy() && !sinks::lacking(s, &s.args[0], flow::LISTED | flow::HIGH | flow::CHECKED | flow::OWNED | flow::SEEN).is_empty();
    let sent = flow.entries.iter().filter(|e| matches!(e.kind, flow::Kind::Event | flow::Kind::Callback)).flat_map(|e| &e.sites).filter(made_up).map(|s| (s.file, s.byte)).collect();
    for f in [false, true].into_iter().flat_map(|client| turns::check(client, &side(client), &sent)) {
        let f = Finding { certain: f.certain, ..ats[&f.file].finding(f.rule, f.severity, f.byte, f.key) };
        if !out.iter().any(|o| (o.rule, &o.resource, &o.file, o.line) == (f.rule, &f.resource, &f.file, f.line)) {
            out.push(f);
        }
    }
    let mut hits = Hits { found: Vec::new(), entry: 0, off: false };
    for (i, e) in flow.entries.iter().enumerate().filter(|(_, e)| e.kind != flow::Kind::Admin) {
        (hits.entry, hits.off) = (i, e.off);
        sec01::check(e, &mut hits);
        sec02::check(e, &mut hits);
        sec03::follow(e, &mut hits);
        sec04::follow(e, &mut hits);
        sec05::follow(e, &mut hits);
        sec08::check(e, &mut hits);
        sec09::check(e, &mut hits);
        sec12::check(e, &mut hits);
        sec13::check(e, &mut hits);
        perf07::check(e, &mut hits);
    }
    for (i, e) in client.entries.iter().enumerate() {
        (hits.entry, hits.off) = (flow.entries.len() + i, e.off);
        sec02::client(e, &mut hits);
        sec07::follow(e, &mut hits);
    }
    let line = |(file, byte): (usize, usize)| ats[&file].source.as_bytes()[..byte].iter().filter(|b| **b == b'\n').count();
    let mut users: HashMap<(&str, usize, usize), Vec<usize>> = HashMap::new();
    for h in &hits.found {
        let entries = users.entry((h.rule, h.at.0, line(h.at))).or_default();
        if !entries.contains(&h.entry) {
            entries.push(h.entry);
        }
    }
    let mut best: HashMap<(&str, usize, usize), Hit> = HashMap::new();
    for mut h in hits.found {
        if users[&(h.rule, h.at.0, line(h.at))].len() > 1 {
            h.at = h.path.first().copied().unwrap_or(h.at);
        }
        let key = (h.rule, h.at.0, line(h.at));
        if best.get(&key).is_none_or(|b| (h.certain, h.severity) > (b.certain, b.severity)) {
            best.insert(key, h);
        }
    }
    let sure: HashSet<(usize, usize)> = best.iter().filter(|(_, h)| h.certain).map(|((_, file, line), _)| (*file, *line)).collect();
    best.retain(|(_, file, line), h| h.key != "sec09.reward" || !sure.contains(&(*file, *line)));
    let mut best: Vec<_> = best.into_iter().collect();
    best.sort_by_key(|(key, _)| *key);
    let mut doubted = HashSet::new();
    best.retain(|(_, h)| h.certain || doubted.insert((h.entry, h.key)));
    let mut lists = HashSet::new();
    best.retain(|((_, file, _), h)| h.key != "perf07.whole_list" || lists.insert(*file));
    for (_, h) in best {
        let e = flow.entries.iter().chain(&client.entries).nth(h.entry).expect("a hit names its entry");
        let place = |(file, byte): (usize, usize)| Place { file: r.files[file].path.clone(), line: line((file, byte)) + 1 };
        let f = Finding { certain: h.certain, entry: Some(place((e.file, e.byte))), path: h.path.into_iter().map(place).collect(), ..ats[&h.at.0].finding(h.rule, h.severity, h.at.1, h.key) };
        let same = |o: &Finding| (o.rule, &o.resource, &o.file, o.line) == (f.rule, &f.resource, &f.file, f.line);
        if !out.iter().any(|o| same(o) && (o.certain, o.severity) > (f.certain, f.severity)) {
            out.retain(|o| !same(o));
            out.push(f);
        }
    }
    let place = |(file, byte): (usize, usize)| (&r.files[file].path, line((file, byte)) + 1);
    let admin: Vec<_> = flow.entries.iter().flat_map(|e| &e.sites).filter(|s| sec04::RUNS.contains(&&*s.name) && s.facts.sender & flow::PERM != 0).map(|s| place((s.file, s.byte))).collect();
    out.retain(|f| f.detail != "sec04.dynamic_code" || f.resource != r.name || !admin.contains(&(&f.file, f.line)));
    backdoors(&ats, &flow, out);
    limits(&ats, flow.cut.into_iter().chain(client.cut.filter(|c| flow.cut != Some(*c))), out);
}

struct Hits {
    found: Vec<Hit>,
    entry: usize,
    off: bool,
}

struct Hit {
    rule: &'static str,
    severity: Severity,
    certain: bool,
    at: (usize, usize),
    path: Vec<(usize, usize)>,
    entry: usize,
    key: &'static str,
}

impl Hits {
    fn place(&mut self, rule: &'static str, severity: Severity, certain: bool, e: &flow::Entry, key: &'static str) {
        self.found.push(Hit { rule, severity, certain: certain && !self.off, at: (e.file, e.byte), path: Vec::new(), entry: self.entry, key });
    }

    fn add(&mut self, rule: &'static str, severity: Severity, certain: bool, s: &flow::Site, key: &'static str) {
        let (at, mut path) = ((s.file, s.byte), s.calls.clone());
        if !path.is_empty() {
            path.push(at);
        }
        self.found.push(Hit { rule, severity, certain: certain && !self.off && !(s.known && sinks::deal(s).is_some()), at, path, entry: self.entry, key });
    }
}

pub fn text(resource: &str, file: &SourceFile, source: &str, out: &mut Vec<Finding>) {
    let at = At { resource, file, source };
    sec04::text(&at, out);
    hidden::text(&at, true, out);
    sec07::text(&at, out);
    sec10::check(&at, out);
}

pub fn unlisted(resource: &str, file: &SourceFile, source: &str, out: &mut Vec<Finding>) {
    let at = At { resource, file, source };
    hidden::text(&at, false, out);
    sec10::check(&at, out);
}

pub fn manifest(resource: &str, file: &SourceFile, source: &str, files: &[SourceFile], remote: &[(String, String)], out: &mut Vec<Finding>) {
    hidden::manifest(&At { resource, file, source }, files, remote, out);
}

pub fn streamed(path: &str) -> bool {
    path.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("stream/"))
}

pub fn asset(resource: &str, file: &SourceFile, header: &[u8; 16], out: &mut Vec<Finding>) {
    perf06::check(resource, file, header, out);
}

pub fn unparsable(resource: &str, file: &SourceFile, source: &str, out: &mut Vec<Finding>) {
    sec04::unparsable(&At { resource, file, source }, out);
}

pub fn states(states: Vec<State>, out: &mut Vec<Finding>) {
    sec05::join(states, out);
}

fn finding(rule: &'static str, severity: Severity, key: &str, at: Option<&Command>) -> Finding {
    let (resource, file, line, snippet) =
        at.map_or((String::new(), "server.cfg".into(), 0, String::new()), |c| (c.resource.clone(), c.file.clone(), c.line, c.args.join(" ")));
    Finding { rule, severity, resource, dir: PathBuf::new(), file, line, detail: key.into(), certain: true, entry: None, path: Vec::new(), start: line, snippet }
}

struct At<'a> {
    resource: &'a str,
    file: &'a SourceFile,
    source: &'a str,
}

impl At<'_> {
    fn finding(&self, rule: &'static str, severity: Severity, byte: usize, key: &str) -> Finding {
        let (line, start, snippet) = snippet(self.source, byte);
        Finding { rule, severity, resource: self.resource.into(), dir: PathBuf::new(), file: self.file.path.clone(), line, detail: key.into(), certain: rule != "SEC-04" || severity >= Severity::High, entry: None, path: Vec::new(), start, snippet }
    }
}

const WIDTH: usize = 240;

fn snippet(source: &str, byte: usize) -> (usize, usize, String) {
    let before = &source.as_bytes()[..byte.min(source.len())];
    let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
    let column = before.len() - before.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let start = line.saturating_sub(2).max(1);
    let lines: Vec<&str> = source.lines().skip(start - 1).take(line + 3 - start).collect();
    let text = lines.iter().enumerate().map(|(i, l)| cut(l, if start + i == line { column } else { 0 })).collect::<Vec<_>>().join("\n");
    (line, start, text)
}

fn cut(line: &str, column: usize) -> &str {
    if line.len() <= WIDTH {
        return line;
    }
    let from = line.floor_char_boundary(column.saturating_sub(WIDTH / 3));
    &line[from..line.floor_char_boundary(from + WIDTH)]
}

#[cfg(test)]
mod tests {
    use super::snippet;

    #[test]
    fn snippets_hold_two_lines_around_the_hit() {
        let src = "a\nb\nc\nd\ne\nf";
        assert_eq!(snippet(src, src.find('d').unwrap()), (4, 2, "b\nc\nd\ne\nf".into()));
        assert_eq!(snippet(src, 0), (1, 1, "a\nb\nc".into()));
        let long = format!("x\n{}HIT{}", "ä".repeat(300), "y".repeat(300));
        let (line, start, text) = snippet(&long, long.find("HIT").unwrap());
        assert_eq!((line, start), (2, 1));
        assert!(text.lines().nth(1).unwrap().contains("HIT") && text.len() < 300);
    }
}
