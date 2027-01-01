use std::collections::{HashMap, HashSet};
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use full_moon::ast::{Call, FunctionCall, If, Index, Prefix, Stmt, Suffix};
use full_moon::node::Node;
use full_moon::visitors::Visitor;
use regex::Regex;

use crate::rules::{perf08, sinks};
use crate::rules::sec10::{NAMED, SECRET};
use crate::{Finding, PARSE_STACK, Place, Resource, UNANALYZABLE, parse_lua, scan_code, server};

const RULES: [&str; 12] = ["SEC-01", "SEC-02", "SEC-03", "SEC-08", "SEC-09", "SEC-12", "SEC-13", "PERF-01", "PERF-02", "PERF-03", "PERF-04", "PERF-05"];
const AROUND: usize = 60;
const MAX_EXCERPT: usize = 20_000;
const MAX_CHANGED: usize = 80;

static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)https?://[^\s"']*/webhooks/[^\s"']+|\b(?:mysql|mariadb|postgres|mongodb)(?:\+srv)?://[^\s"']+"#,
        r"|\b(?:license2?|steam|discord|fivem|xbl|live|ip):[0-9a-z.]{6,}",
        r"|\b\d{1,3}(?:\.\d{1,3}){3}\b|[\w.+-]+@[\w-]+\.[\w.-]+",
        r#"|(?:passw(?:or)?d|secret|token|webhook|api_?key|licen[sc]e_?key|auth)\w*["'\]]*\s*[=:]\s*(?:"([^"\n]{4,})"|'([^'\n]{4,})')"#,
        r#"|\b(?:password|pwd)=([^;"'\s]+)"#,
        r#"|["']([A-Za-z0-9+/_=-]{32,})["']"#,
    ))
    .unwrap()
});

static DANGEROUS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"\b(?:load|loadstring|loadfile|dofile|require|PerformHttpRequest\w*|SetHttpHandler|ExecuteCommand|LoadResourceFile|SaveResourceFile",
        r"|StartResource|StopResource|RegisterNetEvent|RegisterServerEvent|AddEventHandler|RegisterCommand|Trigger\w*Event\w*|RegisterNUICallback|GetConvar\w*",
        r"|os(?:\s*\.\s*\w+)?|io|rawget|rawset|setmetatable|getmetatable|debug|_G|_ENV|exports|Invoke\w*)\b|https?://[^\s\x22']*|\\x[0-9A-Fa-f]{2}|\\\d{2,3}|\\u\{",
    ))
    .unwrap()
});

const HARMLESS: [&str; 3] = ["os.time", "os.date", "os.clock"];

static RUNS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:load|loadstring|loadfile|dofile|PerformHttpRequest\w*|ExecuteCommand|LoadResourceFile|SaveResourceFile|os\s*\.\s*execute|popen)\b|https?://").unwrap()
});

/// Lua 5.4 and what CfxLua adds (`data/shared/citizen/scripting/lua/scheduler.lua` in citizenfx/fivem).
const LUA: &[&str] = &[
    "assert", "error", "ipairs", "next", "pairs", "pcall", "print", "select", "tonumber", "tostring", "type", "xpcall", "warn", "joaat", "vector2", "vector3", "vector4",
    "vec2", "vec3", "vec4", "Wait", "CreateThread", "SetTimeout", "ClearTimeout", "GetPlayers", "GetPlayerIdentifiers", "Player", "Entity", "Citizen.Wait",
    "Citizen.CreateThread", "Citizen.SetTimeout", "Citizen.Await", "promise.new", "json.encode", "json.decode", "os.time", "os.date", "os.clock", "math.abs", "math.ceil",
    "math.floor", "math.fmod", "math.max", "math.min", "math.random", "math.sqrt", "math.tointeger", "math.type", "math.ult", "string.byte", "string.char", "string.find",
    "string.format", "string.gmatch", "string.gsub", "string.len", "string.lower", "string.match", "string.rep", "string.reverse", "string.sub", "string.upper", "table.concat",
    "table.insert", "table.move", "table.pack", "table.remove", "table.sort", "table.unpack", "utf8.char", "utf8.codepoint", "utf8.len", "utf8.offset",
    ":byte", ":find", ":format", ":gmatch", ":gsub", ":len", ":lower", ":match", ":rep", ":reverse", ":sub", ":upper",
];

/// One function on the way from the event to the finding, or the lines around the place if it is too long.
#[derive(Debug)]
pub struct Part {
    pub file: String,
    pub server: bool,
    pub client: bool,
    pub start: usize,
    pub text: String,
    index: usize,
    range: Range<usize>,
}

#[derive(Debug)]
struct Source {
    path: PathBuf,
    text: String,
    utf8: bool,
    /// First and last line of every top level statement.
    statements: Vec<(usize, usize)>,
}

/// One resource after a fresh scan, shared by the drafts of all its findings.
pub struct Scanned {
    root: PathBuf,
    resource: Resource,
    found: Vec<Finding>,
    sources: Mutex<HashMap<usize, Arc<Source>>>,
}

pub struct Draft {
    pub parts: Vec<Part>,
    pub rule: String,
    pub detail: String,
    pub file: String,
    pub line: usize,
    pub certain: bool,
    /// The event, the calls and the sink, as in `Finding.entry` and `Finding.path`.
    pub way: Vec<Place>,
    sources: HashMap<usize, Arc<Source>>,
    private: Vec<String>,
    scan: Arc<Scanned>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct Edit {
    pub search: String,
    pub replace: String,
}

#[derive(Debug)]
pub struct Fixed {
    pub file: String,
    pub path: PathBuf,
    pub old: String,
    pub new: String,
    pub start: usize,
    pub diff: Vec<(char, String)>,
}

/// SEC-04 never: code that means harm could argue for itself. SEC-06 and SEC-10 stand in secrets, PERF-06 has no code.
pub fn askable(rule: &str) -> bool {
    !["SEC-04", "SEC-06", "SEC-10", "PERF-06", UNANALYZABLE].contains(&rule)
}

pub fn fixable(rule: &str, file: &str) -> bool {
    RULES.contains(&rule) && file.to_ascii_lowercase().ends_with(".lua")
}

impl Scanned {
    pub fn new(root: &Path, dir: &Path) -> Result<Arc<Scanned>, &'static str> {
        let root = root.canonicalize().map_err(|_| "fix.changed")?;
        let (resource, found) = on_parse_stack(|| {
            let (resource, _) = server::read_resource(dir.to_path_buf());
            let found = scan_code(&resource, None);
            (resource, found)
        })?;
        Ok(Arc::new(Scanned { root, resource, found, sources: Mutex::default() }))
    }

    pub fn draft(self: &Arc<Self>, file: &str, rule: &str, detail: &str, line: usize) -> Result<Draft, &'static str> {
        on_parse_stack(|| self.cut(file, rule, detail, line))?
    }

    fn source(&self, index: usize) -> Result<Arc<Source>, &'static str> {
        let mut sources = self.sources.lock().map_err(|_| "fix.failed")?;
        if let Some(read) = sources.get(&index) {
            return Ok(read.clone());
        }
        let source = Arc::new(read(&self.root, self.resource.dir.join(&self.resource.files[index].path))?);
        sources.insert(index, source.clone());
        Ok(source)
    }

    fn cut(self: &Arc<Self>, file: &str, rule: &str, detail: &str, line: usize) -> Result<Draft, &'static str> {
        if !askable(rule) || line == 0 {
            return Err("fix.unsupported");
        }
        let (resource, found) = (&self.resource, &self.found);
        let index = |name: &str| resource.files.iter().position(|f| f.path == name && !f.encrypted).ok_or("fix.changed");
        let chosen = index(file)?;
        let finding = found.iter().find(|f| f.file == file && f.rule == rule && f.detail == detail && f.line == line).ok_or("fix.changed")?;

        let (mut sources, mut cuts) = (HashMap::new(), vec![(chosen, line)]);
        for place in finding.entry.iter().chain(&finding.path) {
            cuts.push((index(&place.file)?, place.line));
        }
        let mut ranges = Vec::new();
        for (i, line) in cuts {
            let source = self.source(i)?;
            let (first, last) = around(&source.statements, line);
            sources.insert(i, source);
            ranges.push((i, first, last));
        }
        ranges.sort();
        ranges.dedup_by(|next, kept| {
            let joins = next.0 == kept.0 && next.1 <= kept.2 + 1;
            kept.2 = if joins { kept.2.max(next.2) } else { kept.2 };
            joins
        });

        let mut parts = Vec::new();
        for (index, first, last) in ranges {
            let lines: Vec<&str> = sources[&index].text.split_inclusive('\n').collect();
            let offset = |n: usize| lines[..n.min(lines.len())].iter().map(|l| l.len()).sum::<usize>();
            let range = offset(first - 1)..offset(last);
            let (f, text) = (&resource.files[index], sources[&index].text[range.clone()].replace("\r\n", "\n"));
            parts.push(Part { file: f.path.clone(), server: f.server, client: f.client, start: first, text, index, range });
        }
        if parts.iter().map(|p| p.text.len()).sum::<usize>() > MAX_EXCERPT {
            return Err("fix.too_long");
        }
        if parts.iter().any(|p| p.text.contains("PRIVATE_")) {
            return Err("fix.unsupported");
        }
        let (texts, private) = redact(&parts.iter().map(|p| &*p.text).collect::<Vec<_>>());
        for (part, text) in parts.iter_mut().zip(texts) {
            part.text = text;
        }
        Ok(Draft { parts, rule: rule.into(), detail: detail.into(), file: file.into(), line, certain: finding.certain, way: finding.entry.iter().chain(&finding.path).cloned().collect(), sources, private, scan: self.clone() })
    }
}

fn read(root: &Path, path: PathBuf) -> Result<Source, &'static str> {
    if !path.canonicalize().map_err(|_| "fix.changed")?.starts_with(root) {
        return Err("fix.outside");
    }
    let bytes = fs::read(&path).map_err(|_| "fix.changed")?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let lines = |s: &Stmt| Some((s.start_position()?.line(), s.end_position()?.line()));
    let tree = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lua")) { parse_lua(&text).ok() } else { None };
    let statements = tree.iter().flat_map(|t| t.nodes().stmts()).filter_map(lines).collect();
    Ok(Source { path, utf8: text.as_bytes() == bytes, text, statements })
}

/// First and last line of the outermost statement around a line, which is the function or the event it stands in.
fn around(statements: &[(usize, usize)], line: usize) -> (usize, usize) {
    let (first, last) = (line.saturating_sub(AROUND).max(1), line + AROUND);
    match statements.iter().find(|(a, b)| (*a..=*b).contains(&line)) {
        Some(&(a, b)) if b - a <= 2 * AROUND => (a, b),
        Some(&(a, b)) => (a.max(first), b.min(last)),
        None => (first, last),
    }
}

impl Draft {
    pub fn check(&self, edits: &[Edit]) -> Result<Fixed, &'static str> {
        let mut texts: Vec<String> = self.parts.iter().map(|p| p.text.clone()).collect();
        let mut edited = None;
        for edit in edits {
            let hits: Vec<usize> = texts.iter().enumerate().flat_map(|(i, t)| t.matches(&edit.search).map(move |_| i)).take(2).collect();
            let ([i], false) = (&hits[..], edit.search.trim().is_empty()) else { return Err("fix.no_match") };
            if *edited.get_or_insert(self.parts[*i].index) != self.parts[*i].index {
                return Err("fix.two_files");
            }
            texts[*i] = texts[*i].replacen(&edit.search, &edit.replace.replace("\r\n", "\n"), 1);
        }
        let changed: Vec<(&Part, String)> = self.parts.iter().zip(texts).filter(|(p, text)| p.text != *text).collect();
        let (Some(file), Some((first, _))) = (edited, changed.first()) else { return Err("fix.none") };
        let (source, name, start) = (&self.sources[&file], first.file.clone(), first.start);
        if !source.utf8 {
            return Err("fix.encoding");
        }

        let (mut new, mut at, mut diff) = (String::new(), 0, Vec::new());
        for (part, mut text) in changed {
            if part.text.ends_with('\n') && !text.ends_with('\n') {
                text.push('\n');
            }
            let raw = &source.text[part.range.clone()];
            let crlf = raw.contains("\r\n");
            if part.text.contains('\r') || (crlf && raw.matches('\n').count() != raw.matches("\r\n").count()) {
                return Err("fix.encoding");
            }
            if text.len() > 2 * MAX_EXCERPT || text.contains(['\r', '\0']) {
                return Err("fix.too_big");
            }
            if (0..self.private.len()).any(|i| text.matches(&placeholder(i)).count() > part.text.matches(&placeholder(i)).count()) {
                return Err("fix.unsafe");
            }
            let (was, now) = (self.restore(&part.text), self.restore(&text));
            if now.contains("PRIVATE_") || adds_danger(&was, &now, self.rule == "SEC-08") {
                return Err("fix.unsafe");
            }
            let between = &source.text[at..part.range.start];
            if at > 0 {
                diff.extend(between.lines().map(|l| (' ', l.to_string())));
            }
            diff.extend(self::diff(&was, &now));
            new += between;
            new += &if crlf { now.replace('\n', "\r\n") } else { now };
            at = part.range.end;
        }
        new += &source.text[at..];
        let removed = |line: &str| diff.iter().any(|(tag, l)| *tag == '-' && l.trim() == line.trim());
        if diff.iter().any(|(tag, l)| *tag == '+' && RUNS.is_match(l) && !removed(l)) {
            return Err("fix.unsafe");
        }
        if diff.iter().filter(|(tag, _)| *tag != ' ').count() > MAX_CHANGED {
            return Err("fix.too_big");
        }

        let resource = &self.scan.resource;
        let (was, now) = on_parse_stack(|| (shape(&source.text, if name == self.file { self.line } else { 0 }), shape(&new, 0)))?;
        if self.invents(file, &source.text, &new, &was, &now) {
            return Err("fix.unknown_call");
        }
        let found = on_parse_stack(|| scan_code(resource, Some((file, &new))))?;
        let here = if resource.files[file].path == self.file { self.lines_after(start, &diff) } else { vec![self.line] };
        if found.iter().any(|f| f.file == self.file && f.rule == self.rule && f.detail == self.detail && here.contains(&f.line)) {
            return Err("fix.still_there");
        }
        let (before, after) = (count(&self.scan.found), count(&found));
        let target = (self.rule.clone(), self.detail.clone());
        if self.chosen(&found) >= self.chosen(&self.scan.found) || self.certain && after.get(&target).unwrap_or(&0) >= before.get(&target).unwrap_or(&0) {
            return Err("fix.still_there");
        }
        if after.iter().any(|(key, n)| n > before.get(key).unwrap_or(&0)) {
            return Err("fix.new_finding");
        }
        // Without the check or the payout the scan has nothing to report, but the code is worse.
        let lost = was.there.iter().any(|c| now.calls.get(c).unwrap_or(&0) < &was.calls[c]);
        if self.rule.starts_with("SEC") && (lost || now.conditions < was.conditions) {
            return Err("fix.removes");
        }
        Ok(Fixed { file: name, path: source.path.clone(), old: source.text.clone(), new, start, diff })
    }

    /// Whether the new text calls something that neither Lua, FiveM on this side nor any file of the resource has.
    fn invents(&self, file: usize, old: &str, new: &str, was: &Shape, now: &Shape) -> bool {
        let f = &self.scan.resource.files[file];
        let mut added: Vec<&String> = now.calls.keys().filter(|c| !was.calls.contains_key(*c) && !LUA.contains(&&***c)).collect();
        added.retain(|c| !perf08::exists(c, f.server, f.client) && !LUA.iter().any(|l| l.starts_with(':') && c.ends_with(l)));
        if added.is_empty() {
            return false;
        }
        let lua = self.scan.resource.files.iter().filter(|f| !f.encrypted && f.path.to_ascii_lowercase().ends_with(".lua"));
        let read = lua.filter_map(|f| fs::read(self.scan.resource.dir.join(&f.path)).ok()).map(|b| String::from_utf8_lossy(&b).into_owned());
        let texts: Vec<String> = read.chain([old.to_string()]).collect();
        let word = |name: &str| Regex::new(&format!(r"\b{}\b", regex::escape(name))).unwrap();
        let own = Regex::new(r"\b(?:local\s+function|function|local)\s+(\w+)").unwrap();
        added.iter().any(|call| {
            let name = call.rsplit(['.', ':']).next().unwrap_or(call);
            let here = name == *call && own.captures_iter(new).any(|c| &c[1] == name);
            let core = if name.starts_with(|c: char| c.is_ascii_lowercase()) { "ESX" } else { "QBCore" };
            let of_player = name != *call && sinks::framework(name) && texts.iter().any(|t| t.contains(core));
            !here && !of_player && !texts.iter().any(|t| word(name).is_match(t))
        })
    }

    fn chosen(&self, found: &[Finding]) -> usize {
        found.iter().filter(|f| f.rule == self.rule && f.detail == self.detail).count()
    }

    fn lines_after(&self, start: usize, diff: &[(char, String)]) -> Vec<usize> {
        let (mut old, mut new, mut added, mut hit) = (start, start, Vec::new(), false);
        if self.line < start {
            return vec![self.line];
        }
        for (tag, _) in diff {
            match tag {
                ' ' if hit => return added,
                ' ' if old == self.line => return vec![new],
                ' ' => (old, new, added) = (old + 1, new + 1, Vec::new()),
                '-' => (hit, old) = (hit || old == self.line, old + 1),
                _ => {
                    added.push(new);
                    new += 1;
                }
            }
        }
        if hit { added } else { vec![self.line + new - old] }
    }

    fn restore(&self, text: &str) -> String {
        self.private.iter().enumerate().fold(text.to_string(), |text, (i, value)| text.replace(&placeholder(i), value))
    }
}

/// What a text calls: `f`, `a.b`, `a:b`, how often, and how many conditions it has. What is called on a result or an
/// index starts with the separator.
#[derive(Default)]
struct Shape {
    calls: HashMap<String, usize>,
    conditions: usize,
    line: usize,
    /// Calls that start on `line`.
    there: HashSet<String>,
}

impl Visitor for Shape {
    fn visit_if(&mut self, node: &If) {
        self.conditions += 1 + node.else_if().map_or(0, |e| e.len());
    }

    fn visit_function_call(&mut self, call: &FunctionCall) {
        let mut name = if let Prefix::Name(n) = call.prefix() { n.token().to_string() } else { String::new() };
        let here = call.start_position().is_some_and(|p| p.line() == self.line);
        for suffix in call.suffixes() {
            match suffix {
                Suffix::Index(Index::Dot { name: field, .. }) => {
                    name += &format!(".{}", field.token());
                    continue;
                }
                Suffix::Call(Call::MethodCall(method)) => name += &format!(":{}", method.name().token()),
                Suffix::Call(_) => {}
                _ => name.clear(),
            }
            if !name.is_empty() {
                *self.calls.entry(name.clone()).or_default() += 1;
                self.there.extend(here.then(|| name.clone()));
            }
            name.clear();
        }
    }
}

fn shape(source: &str, line: usize) -> Shape {
    let mut shape = Shape { line, ..Shape::default() };
    if let Ok(tree) = parse_lua(source) {
        shape.visit_ast(&tree);
    }
    shape
}

fn placeholder(i: usize) -> String {
    format!("<PRIVATE_{}>", i + 1)
}

fn on_parse_stack<T: Send>(work: impl FnOnce() -> T + Send) -> Result<T, &'static str> {
    std::thread::scope(|s| {
        let thread = std::thread::Builder::new().stack_size(PARSE_STACK).spawn_scoped(s, work).map_err(|_| "fix.failed")?;
        thread.join().map_err(|_| "fix.failed")
    })
}

fn count(findings: &[Finding]) -> HashMap<(String, String), usize> {
    let mut counts = HashMap::new();
    for f in findings.iter().filter(|f| f.certain) {
        *counts.entry((f.rule.to_string(), f.detail.clone())).or_default() += 1;
    }
    counts
}

/// A text the user typed, with private values taken out for good.
pub fn hide(text: &str) -> String {
    let (mut texts, values) = redact(&[text]);
    (0..values.len()).fold(texts.remove(0), |text, i| text.replace(&placeholder(i), "<removed>"))
}

fn redact(texts: &[&str]) -> (Vec<String>, Vec<String>) {
    let mut values: Vec<String> = Vec::new();
    texts.iter().for_each(|text| collect(text, &mut values));
    if values.is_empty() {
        return (texts.iter().map(|t| t.to_string()).collect(), values);
    }
    let mut longest: Vec<&String> = values.iter().collect();
    longest.sort_by_key(|v| std::cmp::Reverse(v.len()));
    let word = |c: Option<char>| if c.is_some_and(|c| c.is_alphanumeric() || c == '_') { r"\b" } else { "" };
    let patterns: Vec<String> = longest
        .iter()
        .map(|v| match v.len() {
            0..8 => format!("{}{}{}", word(v.chars().next()), regex::escape(v), word(v.chars().next_back())),
            _ => regex::escape(v),
        })
        .collect();
    let all = Regex::new(&patterns.join("|")).unwrap();
    let hide = |c: &regex::Captures| placeholder(values.iter().position(|v| *v == c[0]).unwrap());
    (texts.iter().map(|t| all.replace_all(t, hide).into_owned()).collect(), values)
}

fn collect(text: &str, values: &mut Vec<String>) {
    let named = PRIVATE.captures_iter(text).chain(NAMED.captures_iter(text)).map(|c| c.iter().skip(1).flatten().next().unwrap_or_else(|| c.get(0).unwrap()));
    let mut found: Vec<_> = named.chain(SECRET.find_iter(text)).map(|m| (m.start(), m.as_str())).collect();
    found.sort();
    for (_, value) in found {
        if !values.iter().any(|v| v == value) {
            values.push(value.to_string());
        }
    }
}

fn adds_danger(old: &str, new: &str, convar: bool) -> bool {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for m in DANGEROUS.find_iter(old) {
        *left.entry(m.as_str()).or_default() += 1;
    }
    DANGEROUS.find_iter(new).any(|m| match left.get_mut(m.as_str()) {
        Some(n) if *n > 0 => {
            *n -= 1;
            false
        }
        _ => !HARMLESS.contains(&m.as_str()) && !(convar && m.as_str().starts_with("GetConvar")),
    })
}

fn diff(old: &str, new: &str) -> Vec<(char, String)> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
    let mut len = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            len[i][j] = if a[i] == b[j] { len[i + 1][j + 1] + 1 } else { len[i + 1][j].max(len[i][j + 1]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push((' ', a[i].to_string()));
            (i, j) = (i + 1, j + 1);
        } else if j == b.len() || (i < a.len() && len[i + 1][j] >= len[i][j + 1]) {
            out.push(('-', a[i].to_string()));
            i += 1;
        } else {
            out.push(('+', b[j].to_string()));
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "fx_version 'cerulean'\nserver_script 'server.lua'\n";
    const CODE: &str = "RegisterNetEvent('x:pay', function(name)\n    local hook = 'https://discord.com/api/webhooks/1/abc'\n    MySQL.query('SELECT * FROM users WHERE name = \"' .. name .. '\"')\nend)\n";

    fn draft(root: &Path, dir: &Path, file: &str, rule: &str, detail: &str, line: usize) -> Result<Draft, &'static str> {
        Scanned::new(root, dir)?.draft(file, rule, detail, line)
    }

    fn resource(name: &str, code: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("five_security_fix_{}_{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("fxmanifest.lua"), MANIFEST).unwrap();
        fs::write(dir.join("server.lua"), code).unwrap();
        dir
    }

    fn open(name: &str, code: &str) -> Draft {
        let dir = resource(name, code);
        let line = 1 + code.lines().position(|l| l.contains("MySQL")).unwrap();
        let draft = draft(&dir, &dir, "server.lua", "SEC-03", "sec03.client", line).unwrap();
        fs::remove_dir_all(dir).unwrap();
        draft
    }

    fn edit(search: &str, replace: &str) -> Vec<Edit> {
        vec![Edit { search: search.into(), replace: replace.into() }]
    }

    const QUERY: &str = "    MySQL.query('SELECT * FROM users WHERE name = \"' .. name .. '\"')";
    const SAFE: &str = "    MySQL.query('SELECT * FROM users WHERE name = ?', { name })";

    #[test]
    fn a_good_fix_passes_and_keeps_secrets_and_line_ends() {
        let d = open("good", &CODE.replace('\n', "\r\n"));
        assert!(!d.parts[0].text.contains("webhooks") && d.parts[0].text.contains("'<PRIVATE_1>'") && !d.parts[0].text.contains('\r'));
        let fixed = d.check(&edit(QUERY, SAFE)).unwrap();
        assert_eq!(fixed.new, CODE.replace(QUERY, SAFE).replace('\n', "\r\n"));
        assert_eq!(fixed.diff.iter().map(|d| d.0).collect::<String>(), "  -+ ");
    }

    #[test]
    fn a_hostile_or_broken_answer_is_refused() {
        let d = open("bad", CODE);
        let with = |line: &str| edit(QUERY, &format!("{SAFE}\n{line}"));
        for line in [
            "    load(name)()",
            "    PerformHttpRequest('x', print)",
            "    os.execute(name)",
            "    os.remove('fxmanifest.lua')",
            "    local o = os",
            "    io.open(name, 'w')",
            "    TriggerClientEvent('y', -1, name)",
            "    _G[name]()",
            "    RegisterNetEvent('y', print)",
            "    local u = 'https://example.invalid'",
            "    local s = '\\x6c\\x6f'",
            "    print('<PRIVATE_1>')",
            "    print('<PRIVATE_9>')",
        ] {
            assert_eq!(d.check(&with(line)).unwrap_err(), "fix.unsafe", "{line}");
        }
        assert_eq!(d.check(&edit("not there", "x")).unwrap_err(), "fix.no_match");
        assert_eq!(d.check(&edit("name", "x")).unwrap_err(), "fix.no_match");
        assert_eq!(d.check(&[]).unwrap_err(), "fix.none");
        assert_eq!(d.check(&edit(QUERY, &format!("    print(1)\n{QUERY}"))).unwrap_err(), "fix.still_there");
        assert_eq!(d.check(&edit(QUERY, "    local x = = 1")).unwrap_err(), "fix.new_finding");
        assert_eq!(d.check(&with(&"    print(1)\n".repeat(90))).unwrap_err(), "fix.too_big");
    }

    #[test]
    fn a_running_call_keeps_its_arguments() {
        let call = "    PerformHttpRequest('https://a.invalid/x', print)";
        let d = open("host", &CODE.replace("end)", &format!("{call}\nend)")));
        let fix = |to: &str| d.check(&[edit(QUERY, SAFE), edit(call, to)].concat()).map(|_| ());
        assert_eq!(fix(&call.replace("a.invalid", "b.invalid")), Err("fix.unsafe"));
        assert_eq!(fix(&call.replace("print", "name")), Err("fix.unsafe"));
        assert_eq!(fix(&format!("    if name then\n    {call}\n    end")), Ok(()));
        assert!(d.check(&edit(QUERY, &format!("    local now = os.time()\n{SAFE}"))).is_ok());
    }

    #[test]
    fn a_suspicion_that_comes_to_light_is_no_new_finding() {
        let give = "    exports.ox_inventory:AddItem(source, item, count)";
        let code = format!("local list = Load()\nRegisterNetEvent('x:get', function(item, count)\n    if not IsAllowed(item) then return end\n{give}\nend)\n");
        let dir = resource("hidden", &code);
        let d = draft(&dir, &dir, "server.lua", "SEC-01", "sec01.amount", 4).unwrap();
        fs::remove_dir_all(dir).unwrap();
        let limit = "    if type(count) ~= 'number' or count < 1 or count > 5 then return end";
        assert_eq!(d.check(&edit(give, &format!("{limit}\n{give}"))).map(|_| ()), Ok(()));
        let moved = "    local function give(id, n) exports.ox_inventory:AddItem(id, 'bread', n) end\n    if IsAllowed(source, count) then give(source, count) end";
        assert_eq!(d.check(&edit(give, moved)).map(|_| ()), Err("fix.still_there"));

        let doubt = "    if IsAllowed(source, count) then exports.ox_inventory:AddItem(source, 'bread', count) end";
        let hole = "    exports.ox_inventory:AddItem(source, 'water', count)";
        let code = format!("RegisterNetEvent('x:get', function(count)\n    print(1)\n    print(2)\n{doubt}\n{hole}\nend)\n");
        let dir = resource("swap", &code);
        let d = draft(&dir, &dir, "server.lua", "SEC-01", "sec01.amount", 5).unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert_eq!((d.chosen(&d.scan.found), count(&d.scan.found).values().sum::<usize>()), (2, 1));
        let swap = [edit("    print(1)", &hole.replace("water", "stone")), edit(&format!("{doubt}\n{hole}"), "    print(3)")].concat();
        assert_eq!(d.check(&swap).map(|_| ()), Err("fix.still_there"));
    }

    #[test]
    fn the_chosen_finding_must_go_and_the_next_line_stays_apart() {
        let second = QUERY.replace("users", "jobs");
        let d = open("two", &CODE.replace("end)", &format!("    print(1)\n{second}\nend)")));
        assert_eq!(d.check(&edit(&second, SAFE)).unwrap_err(), "fix.still_there");
        assert!(d.check(&edit(QUERY, SAFE)).is_ok());

        let d = open("end", &format!("{CODE}print('next')\n"));
        let fixed = d.check(&[edit(QUERY, SAFE), edit("end)\n", "end) -- x")].concat()).unwrap();
        assert!(fixed.new.ends_with("end) -- x\nprint('next')\n"));
    }

    #[test]
    fn the_excerpt_holds_the_functions_on_the_way_and_nothing_else() {
        let dir = resource("way", "local other = 1\n\nRegisterNetEvent('x:pay', function(name)\n    Find(name)\nend)\nprint(other)\n");
        fs::write(dir.join("fxmanifest.lua"), "fx_version 'cerulean'\nserver_scripts { 'lib.lua', 'server.lua' }\n").unwrap();
        fs::write(dir.join("lib.lua"), format!("local secret = 1\nfunction Find(name)\n{QUERY}\nend\n")).unwrap();
        let d = draft(&dir, &dir, "lib.lua", "SEC-03", "sec03.client", 3).unwrap();
        let texts: Vec<_> = d.parts.iter().map(|p| (&*p.file, p.start, &*p.text)).collect();
        assert_eq!(texts, [("lib.lua", 2, &*format!("function Find(name)\n{QUERY}\nend\n")), ("server.lua", 3, "RegisterNetEvent('x:pay', function(name)\n    Find(name)\nend)\n")]);

        let fixed = d.check(&edit("    Find(name)", "    Find('fixed')")).unwrap();
        assert!(fixed.path.ends_with("server.lua") && fixed.old.replace("Find(name)", "Find('fixed')") == fixed.new);
        assert_eq!(d.check(&[edit(QUERY, SAFE), edit("    Find(name)", "    Find('fixed')")].concat()).unwrap_err(), "fix.two_files");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn two_places_in_one_file_make_one_diff() {
        let d = open("places", &CODE.replace(QUERY, "    Find(name)").replace("end)\n", &format!("end)\nprint('between')\nfunction Find(name)\n{QUERY}\nend\n")));
        assert_eq!(d.parts.iter().map(|p| p.start).collect::<Vec<_>>(), [1, 6]);
        let fixed = d.check(&[edit("    Find(name)", "    print(1)\n    Find(name)"), edit(QUERY, SAFE)].concat()).unwrap();
        assert_eq!((fixed.start, fixed.diff.iter().map(|d| d.0).collect::<String>()), (1, "  +    -+ ".into()));
        assert_eq!(fixed.diff[5].1, "print('between')");
    }

    #[test]
    fn a_long_function_is_cut_around_the_place() {
        let code = format!("RegisterNetEvent('x:pay', function(name)\n{}{QUERY}\n{}end)\n", "    print(1)\n".repeat(200), "    print(2)\n".repeat(200));
        let d = open("long", &code);
        assert_eq!(d.parts.iter().map(|p| (p.start, p.text.lines().count())).collect::<Vec<_>>(), [(1, 61), (142, 121)]);
        assert_eq!(around(&[], 1), (1, 61));
    }

    #[test]
    fn a_deeply_nested_manifest_does_not_crash() {
        let dir = resource("deep", CODE);
        fs::write(dir.join("fxmanifest.lua"), format!("{MANIFEST}x({}1{})\n", "{".repeat(4000), "}".repeat(4000))).unwrap();
        assert!(draft(&dir, &dir, "server.lua", "SEC-03", "sec03.client", 3).is_ok());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_fix_may_not_invent_functions() {
        let dir = resource("invents", &format!("local function Known() end\n{CODE}"));
        fs::write(dir.join("other.lua"), "function Shared.Trim(text) return text end\n").unwrap();
        fs::write(dir.join("fxmanifest.lua"), "fx_version 'cerulean'\nserver_scripts { 'other.lua', 'server.lua' }\n").unwrap();
        let d = draft(&dir, &dir, "server.lua", "SEC-03", "sec03.client", 4).unwrap();
        let line = "    MySQL.query('SELECT * FROM users WHERE name = \"' .. name .. '\"')\n";
        let with = |first: &str| {
            let replace = format!("    {first}\n    MySQL.query('SELECT * FROM users WHERE name = ?', {{ name }})\n");
            d.check(&[Edit { search: line.into(), replace }]).map(|_| ())
        };
        for good in ["if type(name) ~= 'string' then return end", "name = name:lower()", "name = tostring(name):sub(1, 20)", "Known()", "name = Shared.Trim(name)", "local ped = GetPlayerPed(source)"] {
            assert_eq!(with(good), Ok(()), "{good}");
        }
        for bad in ["name = Sanitize(name)", "name = Shared.Escape(name)", "name = string.trim(name)", "local far = GetDistanceBetweenCoords(0.0, 0.0, 0.0, 1.0, 1.0, 1.0, true)", "Shared.Player(source).kick()"] {
            assert_eq!(with(bad), Err("fix.unknown_call"), "{bad}");
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_fix_may_not_delete_the_check_or_the_payout() {
        let check = "    if Player.PlayerData.money.cash < 50 then\n        return\n    end\n";
        let pay = "    Player.Functions.RemoveMoney('cash', 50)\n";
        let code = format!("RegisterNetEvent('x:buy', function()\n    local Player = QBCore.Functions.GetPlayer(source)\n{check}    Wait(100)\n{pay}    Player.Functions.AddItem('bread', 1)\nend)\n");
        let dir = resource("removes", &code);
        let scan = Scanned::new(&dir, &dir).unwrap();
        let f = scan.found.iter().find(|f| f.rule == "SEC-13").unwrap_or_else(|| panic!("{:?}", scan.found));
        let d = scan.draft("server.lua", "SEC-13", &f.detail, f.line).unwrap();
        assert_eq!(d.check(&edit(check, "")).map(|_| ()), Err("fix.removes"));
        let paid = "    if not Player.Functions.RemoveMoney('cash', 50) then return end\n";
        assert!(d.check(&edit(pay, paid)).is_ok(), "{:?}", d.check(&edit(pay, paid)).err());

        let d = draft(&dir, &dir, "server.lua", "SEC-13", &f.detail, f.line).unwrap();
        let line = code.lines().nth(f.line - 1).unwrap();
        assert_eq!(d.check(&edit(&format!("{line}\n"), "")).map(|_| ()), Err("fix.removes"), "{line}");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_suspicion_can_be_fixed() {
        let code = "RegisterNetEvent('x:go', function()\n    AddMoney(source)\nend)\nfunction AddMoney(id)\n    ESX.GetPlayerFromId(id).addMoney(500)\nend\n";
        let dir = resource("doubtful", code);
        let d = draft(&dir, &dir, "server.lua", "SEC-09", "sec09.reward", 5).unwrap();
        let guard = "local last = {}\nRegisterNetEvent('x:go', function()\n    if last[source] and os.time() - last[source] < 60 then return end\n    last[source] = os.time()\n";
        let edits = [Edit { search: "RegisterNetEvent('x:go', function()\n".into(), replace: guard.into() }];
        assert!(!d.certain);
        assert!(d.check(&edits).is_ok(), "{:?}", d.check(&edits).err());
        assert_eq!(d.check(&[Edit { search: "addMoney(500)".into(), replace: "addMoney(400)".into() }]).err(), Some("fix.still_there"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_item_is_used_only_by_who_has_it() {
        let call = "    ESX.UseItem(source, item)\n";
        let code = format!("RegisterNetEvent('x:use', function(item)\n    local xPlayer = ESX.GetPlayerFromId(source)\n{call}end)\nConfig = {{ Items = {{ {{ name = 'bread' }} }} }}\n");
        let dir = resource("use", &code);
        let d = draft(&dir, &dir, "server.lua", "SEC-01", "sec01.item", 3).unwrap();
        let guard = |test: &str| edit(call, &format!("    {test} then\n    {call}    end\n"));
        assert_eq!(d.check(&edit(call, &format!("    for _, i in pairs(Config.Items) do\n        if i.name == item then\n        {call}        end\n    end\n"))).err(), Some("fix.still_there"));
        assert!(d.check(&guard("if xPlayer.getInventoryItem(item).count > 0")).is_ok(), "{:?}", d.check(&guard("if xPlayer.getInventoryItem(item).count > 0")).err());
        assert_eq!(d.check(&guard("if xPlayer.GetItemByName(item)")).err(), Some("fix.unknown_call"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_the_user_types_loses_its_secrets() {
        assert_eq!(hide("Der Server hat 10.20.30.40, sonst nichts"), "Der Server hat <removed>, sonst nichts");
    }

    #[test]
    fn a_suspicion_gets_an_excerpt_but_secrets_and_backdoors_never_do() {
        assert!(["SEC-01", "SEC-07", "SEC-13", "PERF-08"].iter().all(|r| askable(r)));
        let hidden = "RegisterNetEvent('x:go', function()\n    AddMoney(source)\nend)\nfunction AddMoney(id)\n    ESX.GetPlayerFromId(id).addMoney(500)\nend\n";
        let dir = resource("doubt", hidden);
        let scan = Scanned::new(&dir, &dir).unwrap();
        let d = scan.draft("server.lua", "SEC-09", "sec09.reward", 5).unwrap();
        assert!(!d.certain && d.parts.len() == 1 && d.parts[0].text == hidden);
        assert_eq!(scan.draft("server.lua", "SEC-10", "sec10.webhook", 5).err(), Some("fix.unsupported"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn drafts_only_what_may_be_sent() {
        let dir = resource("draft", CODE);
        let try_draft = |root: &Path, file, rule, line| draft(root, &dir, file, rule, "sec03.client", line).map(|_| ()).unwrap_err();
        assert_eq!(try_draft(&dir, "server.lua", "SEC-04", 3), "fix.unsupported");
        assert_eq!(try_draft(&dir, "server.lua", "SEC-03", 2), "fix.changed");
        assert_eq!(try_draft(&dir.join("..").join("elsewhere"), "server.lua", "SEC-03", 3), "fix.changed");
        let other = resource("other", CODE);
        assert_eq!(try_draft(&other, "server.lua", "SEC-03", 3), "fix.outside");
        fs::remove_dir_all(other).unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn redacts_private_values() {
        for (text, sent) in [
            ("Config.ApiToken = 'abcd1234'", "Config.ApiToken = '<PRIVATE_1>'"),
            ("['password'] = \"hunter22\"", "['password'] = \"<PRIVATE_1>\""),
            ("{ 'license:0123456789abcdef', '10.0.0.7' }", "{ '<PRIVATE_1>', '<PRIVATE_2>' }"),
            ("-- mail me@example.invalid", "-- mail <PRIVATE_1>"),
            ("a('10.0.0.7') b('10.0.0.7')", "a('<PRIVATE_1>') b('<PRIVATE_1>')"),
            ("'server=x;password=hunter22;database=y'", "'server=x;password=<PRIVATE_1>;database=y'"),
            ("password = \"it's me\"", "password = \"<PRIVATE_1>\""),
            ("password = 'hunter22' if x == 'hunter22'", "password = '<PRIVATE_1>' if x == '<PRIVATE_1>'"),
            ("auth = 'user' users(user)", "auth = '<PRIVATE_1>' users(<PRIVATE_1>)"),
            ("local token = GetToken(source)", "local token = GetToken(source)"),
            ("encryption_key = 'a1b2c3d4e5f6g7h8i9j0k1l2'", "encryption_key = '<PRIVATE_1>'"),
        ] {
            assert_eq!(redact(&[text]).0[0], sent);
        }
        // Built here, so no secret scanner takes the test for a leak.
        for secret in [format!("M{}.{}.{}", "a".repeat(24), "b".repeat(6), "c".repeat(30)), format!("sk-ant-{}", "a".repeat(24))] {
            assert_eq!(redact(&[&format!("local bot = '{secret}'")]).0[0], "local bot = '<PRIVATE_1>'");
        }
    }
}
