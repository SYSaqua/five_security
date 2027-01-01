mod cfg;
pub mod fix;
pub mod manifest;
mod rules;
mod server;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Read};
use std::panic;
use std::path::{Path, PathBuf};

use full_moon::LuaVersion;
use rayon::prelude::*;
use serde::Serialize;

pub const UNANALYZABLE: &str = "UNANALYZABLE";

#[derive(Debug, Serialize)]
pub struct Report {
    pub resources: Vec<Resource>,
    pub findings: Vec<Finding>,
}

#[derive(Debug, Serialize)]
pub struct Resource {
    pub name: String,
    pub dir: PathBuf,
    pub escrow: bool,
    pub files: Vec<SourceFile>,
    pub refs: Vec<String>,
    #[serde(skip)]
    pub oal: bool,
    #[serde(skip)]
    pub unlisted: Vec<SourceFile>,
    #[serde(skip)]
    pub remote: Vec<(String, String)>,
}

#[derive(Debug, Serialize)]
pub struct SourceFile {
    pub path: String,
    pub server: bool,
    pub client: bool,
    pub script: bool,
    pub encrypted: bool,
}

#[derive(Debug, Serialize)]
pub struct Finding {
    pub rule: &'static str,
    pub severity: Severity,
    pub resource: String,
    /// The folder of the resource. Empty for what `server.cfg` loads.
    pub dir: PathBuf,
    pub file: String,
    pub line: usize,
    pub detail: String,
    pub certain: bool,
    pub entry: Option<Place>,
    /// The calls from the entry to the sink, then the sink. Empty if the entry holds the sink itself.
    pub path: Vec<Place>,
    pub start: usize,
    pub snippet: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Place {
    pub file: String,
    pub line: usize,
}

impl Finding {
    fn unanalyzable(resource: String, file: String, line: usize, detail: String) -> Self {
        Finding { rule: UNANALYZABLE, severity: Severity::Info, resource, dir: PathBuf::new(), file, line, detail, certain: true, entry: None, path: Vec::new(), start: 0, snippet: String::new() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub enum Severity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

pub fn scan(root: &Path) -> io::Result<Report> {
    let is_server = root.join("server.cfg").is_file() && root.join("resources").is_dir();
    let (mut dirs, mut findings) = (Vec::new(), Vec::new());
    if !is_server && server::manifest_path(root).is_some() {
        dirs.push(root.to_path_buf());
    } else {
        let (resources, mut seen) = (root.join("resources"), HashSet::new());
        let any = !resources.is_dir() && root.file_name().is_none_or(|name| name != "resources");
        server::find_resources(if resources.is_dir() { &resources } else { root }, any, &mut seen, &mut dirs, &mut findings)?;
        if seen.len() >= server::MAX_FOLDERS {
            return Err(io::Error::other("setup.too_many"));
        }
    }
    if !is_server {
        if dirs.is_empty() {
            return Err(io::Error::new(io::ErrorKind::NotFound, "folder holds no resource"));
        }
        findings.push(Finding::unanalyzable(String::new(), "server.cfg".into(), 0, "cfg.no_server".into()));
    }
    let pool = rayon::ThreadPoolBuilder::new().stack_size(PARSE_STACK).build().map_err(io::Error::other)?;
    Ok(pool.install(|| {
        let mut report = scan_resources(dirs, findings);
        if is_server && let Some(commands) = cfg::read(root, &report.resources, &mut report.findings) {
            rules::config(&commands, &report.resources, &mut report.findings);
        }
        report
    }))
}

fn scan_resources(dirs: Vec<PathBuf>, mut findings: Vec<Finding>) -> Report {
    let mut resources = Vec::new();
    for (resource, finding) in dirs.into_par_iter().map(server::read_resource).collect::<Vec<_>>() {
        resources.push(resource);
        findings.extend(finding);
    }
    resources.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.dir.cmp(&b.dir)));
    findings.par_extend(resources.par_iter().flat_map_iter(scan_files));
    Report { resources, findings }
}

fn scan_files(r: &Resource) -> Vec<Finding> {
    let mut out = scan_code(r, None);
    hidden_files(r, &mut out);
    for f in r.files.iter().filter(|f| !f.encrypted && rules::streamed(&f.path)) {
        let mut header = [0u8; 16];
        if fs::File::open(r.dir.join(&f.path)).and_then(|mut file| file.read_exact(&mut header)).is_ok() {
            rules::asset(&r.name, f, &header, &mut out);
        }
    }
    out.iter_mut().for_each(|f| f.dir = r.dir.clone());
    out
}

fn scan_code(r: &Resource, instead: Option<(usize, &str)>) -> Vec<Finding> {
    let (mut out, mut states, mut scripts) = (Vec::new(), Vec::new(), Vec::new());
    for (i, f) in r.files.iter().enumerate().filter(|(_, f)| !f.encrypted && rules::scanned(f)) {
        let source = match instead.filter(|(n, _)| *n == i) {
            Some((_, text)) => text.to_string(),
            None => match fs::read(r.dir.join(&f.path)) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(e) => {
                    out.push(Finding::unanalyzable(r.name.clone(), f.path.clone(), 0, e.to_string()));
                    continue;
                }
            },
        };
        guarded(r, &f.path, &mut out, |out| scripts.extend(scan_source(r, i, source, out, &mut states)));
    }
    rules::states(states, &mut out);
    let (scripts, others): (Vec<_>, Vec<_>) = scripts.into_iter().partition(|s| r.files[s.file].script);
    guarded(r, "", &mut out, |out| rules::loaded(r, others, out));
    guarded(r, "", &mut out, |out| rules::follow(r, scripts, out));
    out
}

fn guarded(r: &Resource, file: &str, out: &mut Vec<Finding>, work: impl FnOnce(&mut Vec<Finding>)) {
    if panic::catch_unwind(panic::AssertUnwindSafe(|| work(out))).is_err() {
        out.push(Finding::unanalyzable(r.name.clone(), file.into(), 0, "scan.panicked".into()));
    }
}

fn scan_source(r: &Resource, file: usize, source: String, out: &mut Vec<Finding>, states: &mut Vec<rules::State>) -> Option<rules::Source> {
    let f = &r.files[file];
    rules::text(&r.name, f, &source, out);
    if !Path::new(&f.path).extension().is_some_and(|e| e.eq_ignore_ascii_case("lua")) && !rules::hidden::runs_as(f, ".lua") {
        return None;
    }
    match parse_lua(&source) {
        Ok(ast) => {
            rules::lua(r, f, &source, &ast, out, states);
            Some(rules::Source::new(file, source, &ast))
        }
        Err((line, detail)) => {
            out.push(Finding::unanalyzable(r.name.clone(), f.path.clone(), line, detail));
            rules::unparsable(&r.name, f, &source, out);
            None
        }
    }
}

fn hidden_files(r: &Resource, out: &mut Vec<Finding>) {
    const MAX: u64 = 32 << 20;
    let read = |path: &str| {
        let mut bytes = Vec::new();
        fs::File::open(r.dir.join(path)).and_then(|f| f.take(MAX).read_to_end(&mut bytes)).ok().map(|_| bytes)
    };
    if let Some(name) = server::manifest_path(&r.dir).and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
        && let Some(bytes) = read(&name)
    {
        let file = SourceFile { path: name, server: false, client: false, script: false, encrypted: false };
        rules::manifest(&r.name, &file, &String::from_utf8_lossy(&bytes), &r.files, &r.remote, out);
    }
    for (f, listed) in r.files.iter().map(|f| (f, true)).chain(r.unlisted.iter().map(|f| (f, false))) {
        let media = rules::hidden::is_media(&f.path) && !rules::scanned(f);
        if f.encrypted || !rules::hidden::reads(&f.path) || (listed && !media) {
            continue;
        }
        let Some(bytes) = read(&f.path) else { continue };
        if media {
            rules::hidden::media(&r.name, f, &bytes, out);
        } else {
            rules::unlisted(&r.name, f, &String::from_utf8_lossy(&bytes), out);
        }
    }
    let mut best: HashMap<(String, usize), (bool, Severity)> = HashMap::new();
    for f in out.iter().filter(|f| f.rule == "SEC-04") {
        let b = best.entry((f.file.clone(), f.line)).or_insert((f.certain, f.severity));
        *b = (*b).max((f.certain, f.severity));
    }
    out.retain(|f| f.rule != "SEC-04" || (best.get(&(f.file.clone(), f.line)) == Some(&(f.certain, f.severity)) && best.remove(&(f.file.clone(), f.line)).is_some()));
}

/// Windows reserves the stack without committing it, so it costs address space only.
pub const PARSE_STACK: usize = 256 << 20;

/// Measured with full_moon 3.0: a debug build parses 1.4x this on PARSE_STACK, a release build 2x. Past it the stack
/// overflows, which no `catch_unwind` survives.
pub const NESTING_LIMIT: usize = 10_000;

pub fn parse_lua(source: &str) -> Result<full_moon::ast::Ast, (usize, String)> {
    parse_strict(source).or_else(|e| match tolerant(source) {
        Some(again) => parse_strict(&again).map_err(|_| e),
        None => Err(e),
    })
}

/// full_moon panics on some input (#359), so a panic counts as a parse error.
fn parse_strict(source: &str) -> Result<full_moon::ast::Ast, (usize, String)> {
    let parsed = panic::catch_unwind(|| {
        let depth = nesting(source);
        if depth > NESTING_LIMIT {
            return Err((0, format!("nesting {depth} exceeds {NESTING_LIMIT}")));
        }
        full_moon::parse_fallible(source, LuaVersion::cfxlua())
            .into_result()
            .map_err(|errors| errors.first().map_or((0, "parse error".into()), |e| (e.range().0.line(), e.error_message().into_owned())))
    });
    parsed.unwrap_or_else(|_| Err((0, "parser panicked".into())))
}

/// full_moon 3.0 refuses what FXServer's Lua runs: empty statements (`;;`, `do ;`, Lua 5.4 manual §3.3.1) and safe
/// navigation other than `a?.b` (`a?[k]`, `a?:m()`, `f?()`, full-moon #360).
fn tolerant(source: &str) -> Option<String> {
    let (b, mut out) = (source.as_bytes(), source.as_bytes().to_vec());
    let (mut open, mut last, mut i) = (Vec::new(), &b";"[..], 0);
    while i < b.len() {
        let from = i;
        match b[i] {
            c if c.is_ascii_whitespace() => {
                i += 1;
                continue;
            }
            b'-' if b[i..].starts_with(b"--") => {
                i = long_bracket(b, i + 2).unwrap_or_else(|| find(b, i, b"\n"));
                continue;
            }
            b'/' if b[i..].starts_with(b"/*") => {
                i = find(b, i + 2, b"*/");
                continue;
            }
            quote @ (b'"' | b'\'' | b'`') => {
                i += 1;
                while i < b.len() && b[i] != quote && b[i] != b'\n' {
                    i += if b[i] != b'\\' { 1 } else if b[i..].starts_with(b"\\\r\n") { 3 } else { 2 };
                }
                i += 1;
            }
            b'[' => i = long_bracket(b, i).unwrap_or(i + 1),
            c if c.is_ascii_alphanumeric() || c == b'_' => {
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1;
                }
                match &b[from..i] {
                    b"function" | b"do" | b"if" | b"repeat" => open.push(b'f'),
                    b"end" | b"until" => _ = open.pop(),
                    _ => {}
                }
            }
            c => {
                i += 1;
                let next = b[i..].iter().find(|c| !c.is_ascii_whitespace());
                match c {
                    b'{' => open.push(c),
                    b'}' => _ = open.pop(),
                    // `f(); (g)()` needs its `;`, or the two become one call.
                    b';' if open.last() != Some(&b'{') && (next != Some(&b'(') || matches!(last, b";" | b"do" | b"then" | b"else" | b"repeat")) => {
                        out[from] = b' ';
                        continue;
                    }
                    b'?' if matches!(next, Some(b'[' | b'(' | b':')) || (next == Some(&b'.') && b[i] != b'.') => out[from] = b' ',
                    _ => {}
                }
            }
        }
        last = &b[from..i.min(b.len())];
    }
    (out != b).then(|| String::from_utf8(out).ok()).flatten()
}

fn long_bracket(b: &[u8], at: usize) -> Option<usize> {
    let level = b.get(at + 1..).filter(|_| b[at] == b'[')?.iter().take_while(|c| **c == b'=').count();
    let close = [b"]", "=".repeat(level).as_bytes(), b"]"].concat();
    (b.get(at + 1 + level) == Some(&b'[')).then(|| find(b, at + 2 + level, &close))
}

fn find(b: &[u8], from: usize, what: &[u8]) -> usize {
    b.get(from..).and_then(|rest| rest.windows(what.len()).position(|w| w == what)).map_or(b.len(), |i| from + i + what.len())
}

/// full_moon's stack use in units of about 3 KB, measured on a release build: a block opener 10, a bracket 2, an
/// operator 1.
fn nesting(source: &str) -> usize {
    use full_moon::tokenizer::{Lexer, LexerResult, Symbol, TokenType};

    let mut lexer = Lexer::new_lazy(source, LuaVersion::cfxlua());
    let (mut open, mut outer, mut chain, mut max) = (Vec::<(usize, usize)>::new(), 0usize, 0usize, 0usize);
    while let Some(LexerResult::Ok(token) | LexerResult::Recovered(token, _)) = lexer.process_next() {
        let TokenType::Symbol { symbol } = token.token_type() else { continue };
        let weight = match symbol {
            Symbol::Function | Symbol::Do | Symbol::If | Symbol::Repeat => 10,
            Symbol::LeftParen | Symbol::LeftBrace => 2,
            Symbol::LeftBracket => 100,
            _ => 0,
        };
        if weight > 0 {
            open.push((weight, chain));
            outer += weight + chain;
            chain = 0;
        } else if matches!(symbol, Symbol::RightParen | Symbol::RightBrace | Symbol::RightBracket | Symbol::End | Symbol::Until) {
            if let Some((weight, interrupted)) = open.pop() {
                outer -= weight + interrupted;
                chain = interrupted;
            }
        } else if matches!(
            symbol,
            Symbol::Comma | Symbol::Semicolon | Symbol::Local | Symbol::Return | Symbol::Then | Symbol::Else | Symbol::ElseIf | Symbol::In
                | Symbol::Equal | Symbol::PlusEqual | Symbol::MinusEqual | Symbol::StarEqual | Symbol::SlashEqual | Symbol::CaretEqual
                | Symbol::AmpersandEqual | Symbol::PipeEqual | Symbol::DoubleLessThanEqual | Symbol::DoubleGreaterThanEqual
        ) {
            chain = 0;
        } else if matches!(
            symbol,
            Symbol::Plus | Symbol::Minus | Symbol::Star | Symbol::Slash | Symbol::DoubleSlash | Symbol::Percent | Symbol::Caret
                | Symbol::TwoDots | Symbol::TwoEqual | Symbol::TildeEqual | Symbol::LessThan | Symbol::LessThanEqual
                | Symbol::GreaterThan | Symbol::GreaterThanEqual | Symbol::And | Symbol::Or | Symbol::Not | Symbol::Hash
                | Symbol::Tilde | Symbol::Ampersand | Symbol::Pipe | Symbol::DoubleLessThan | Symbol::DoubleGreaterThan
        ) {
            chain += 1;
        }
        max = max.max(outer + chain);
    }
    max
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Re-run after a full_moon update: an overflow here aborts the test binary.
    #[test]
    fn nesting_guard_matches_the_parse_stack() {
        let cases = [
            ("(", ")", 2, false),
            ("{", "}", 2, false),
            ("f(", ")", 2, false),
            ("a .. ", "", 1, false),
            ("- ", "", 1, false),
            ("not ", "", 1, false),
            ("if a then ", "end ", 10, true),
            ("local function f() ", "end ", 10, true),
        ];
        for (open, close, per_level, statement) in cases {
            let fit = (NESTING_LIMIT - 2) / per_level;
            for (levels, ok) in [(fit, true), (NESTING_LIMIT / per_level + 1, false)] {
                let body = format!("{}{}{}", open.repeat(levels), if statement { "" } else { "a" }, close.repeat(levels));
                let src = if statement { body } else { format!("local x = {body}") };
                let parsed = std::thread::Builder::new().stack_size(PARSE_STACK).spawn(move || parse_lua(&src).map(|_| ()));
                assert_eq!(parsed.unwrap().join().unwrap().is_ok(), ok, "{open:?} x {levels}");
            }
        }
    }

    #[test]
    fn the_rules_fit_the_parse_stack() {
        let shapes = [("(", "a", ")", 2), ("{", "a", "}", 2), ("f(", "a", ")", 2), ("string.format(", "a", ")", 2), ("a .. ", "a", "", 1), ("not ", "a", "", 1), ("function() return ", "a", " end", 10)];
        let blocks = [("if a then ", "end ", 10), ("while true do Wait(0) ", "end ", 10), ("for _, p in pairs(GetPlayers()) do ", "end ", 10), ("local function f() ", "end ", 10)];
        let expressions = shapes.map(|(open, middle, close, per)| {
            let n = NESTING_LIMIT / per - 20;
            format!("RegisterNetEvent('e', function(a) local x = {}{middle}{} end)", open.repeat(n), close.repeat(n))
        });
        let statements = blocks.map(|(open, close, per)| {
            let n = NESTING_LIMIT / per - 20;
            format!("RegisterNetEvent('e', function(a) {} MySQL.query(a) {} end)", open.repeat(n), close.repeat(n))
        });
        for source in expressions.into_iter().chain(statements) {
            let file = SourceFile { path: "a.lua".into(), server: true, client: true, script: true, encrypted: false };
            let r = Resource { name: "r".into(), dir: "".into(), escrow: false, files: vec![file], refs: vec![], oal: true, unlisted: vec![], remote: vec![] };
            let start = source[..60].to_string();
            let work = move || {
                let (mut out, mut states) = (Vec::new(), Vec::new());
                let script = scan_source(&r, 0, source, &mut out, &mut states);
                assert!(script.is_some(), "refused");
                rules::follow(&r, script.into_iter().collect(), &mut out);
            };
            assert!(std::thread::Builder::new().stack_size(PARSE_STACK).spawn(work).unwrap().join().is_ok(), "{start}");
        }
    }

    #[test]
    fn stray_semicolons_and_safe_navigation_parse() {
        for src in [
            "local x = 1;;\nf()",
            ";f();;;g()",
            "do ; f() end",
            "if a then ; f() else ; g() end",
            "repeat ; f() until x;",
            "function f() ; return 1; end;",
            "local t = { 1; 2; function() ; f();; end };;",
            "f();;(g)()",
            "local y = a?[k]",
            "a?:m()",
            "f?()",
            "local z = a ? .b",
            "local s = 'a;;b' -- c;;d\n;; local l = [[ ;; ? ( ]] --[==[ ]] ;; ]==] ;; /* ;; */ f()",
        ] {
            assert!(parse_strict(src).is_err(), "full_moon parses {src:?} now, no rewrite needed");
            let ast = parse_lua(src).unwrap_or_else(|e| panic!("{src:?}: {e:?}"));
            assert_eq!(ast.to_string().len(), src.len());
        }
        let kept = tolerant("local s = 'a;;b';; local t = { 1; 2 } --;;\nf(); (g)()").unwrap();
        assert_eq!(kept, "local s = 'a;;b'   local t = { 1; 2 } --;;\nf(); (g)()");
        assert_eq!(parse_lua("f();;(g)()").unwrap().nodes().stmts().count(), 2);
        assert_eq!(parse_lua("f() ; ; ; (g)()").unwrap().nodes().stmts().count(), 2);
        for src in ["x;;'", "x;;'\\", "x;;--[[", "x;;[==[", "x;;/*", "x;;?", ";;[", "é;;ü"] {
            let _ = parse_lua(src);
        }
    }

    #[test]
    fn plain_code_stays_far_below_the_limit() {
        let src = "local t = { 1, 2, 3 }\nfor i = 1, #t do\n  if t[i] > 1 and t[i] < 3 then print(('x'):rep(t[i]) .. '!') end\nend";
        assert!(nesting(src) < 200, "{}", nesting(src));
    }
}
