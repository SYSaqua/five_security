//! Patterns after the Cfx forum threads and the MIT-licensed blum-panel-fivem-backdoor-analysis and fxsweep
//! (docs/tech/BACKDOORS.md).

use std::path::PathBuf;
use std::sync::LazyLock;

use regex::{Regex, bytes};

use super::{At, ext};
use crate::{Finding, Severity, SourceFile};

const FONTS: [&str; 5] = ["ttf", "otf", "woff", "woff2", "eot"];
const MEDIA: [&str; 13] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "mp3", "ogg", "wav", "webm", "mp4", "avif"];
const CODE: [&str; 6] = ["lua", "js", "mjs", "cjs", "html", "htm"];
const OTHER: [&str; 11] = ["json", "cfg", "svg", "css", "txt", "log", "dat", "bin", "map", "xml", "ini"];

pub fn reads(path: &str) -> bool {
    let ext = ext(path);
    ext.is_empty() || [&FONTS[..], &MEDIA, &CODE, &OTHER].iter().any(|list| list.contains(&ext.as_str()))
}

/// FXServer picks the runtime by `strstr(fileName, ".lua")` and `".js"` (fivem `9ca335d`, `LuaScriptRuntime.cpp:1667`,
/// `NodeScriptRuntime.cpp:604`), so `font.lua.ttf` runs as Lua.
pub fn runs_as(file: &SourceFile, kind: &str) -> bool {
    file.script && file.path.to_ascii_lowercase().contains(kind)
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

/// Byte patterns: Unicode classes make a search through megabytes of binary slow.
fn bytes(pattern: &str) -> bytes::Regex {
    bytes::Regex::new(pattern).unwrap()
}

static KNOWN: LazyLock<bytes::Regex> = LazyLock::new(|| {
    bytes(concat!(
        r"(?i-u)\b(?:cipher-panel\.me|ciphercheats\.com|blum-panel\.(?:me|com)|warden-panel\.me|gfxpanel\.org|fivems\.lt|9ns1\.com|2ns3\.net",
        r"|fivemgtax\.com|0xchitado\.com|2312321321321213\.com|bhlool\.com|flowleakz\.org|giithub\.net|l00x\.org",
        r"|monloox\.com|noanimeisgay\.com|z1lly\.org)\b",
        r"|\b(?:helpEmptyCode|onServerResourceFail|JohnsUrUncle)\b|txadmin:js_create|GlobalState\.(?:miauss|ggWP)\b",
        // Malware in every version (GHSA-fc78-r45j-m7f5).
        r#"|"fivem-monitor""#,
    ))
});
static REPORTED: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(?:cfxre\.com|thedreamoffivem\.com|keyx\.club|dark-utilities\.xyz)\b"));
static OBFUSCATOR: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\b(?:protected|obfuscated) (?:using|with|by) |\blura\.ph\b|\bMoonSec V\d|\bIronBrew\b|\bBoronide\b|\bwearedevs\.net/obfuscator"));
static JS_NAMES: LazyLock<Regex> = LazyLock::new(|| re(r"\b_0x[0-9a-f]{4,6}\b"));

static EXEC: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"\beval\s*\(|\(\s*0\s*,\s*eval\s*\)|\[\s*['"]eval['"]\s*\]|\bnew\s+Function\s*\(|\brunIn(?:This|New)?Context\s*\(|\bnew\s+vm\.Script\s*\("#)
});
static XOR: LazyLock<Regex> = LazyLock::new(|| re(r"fromCharCode\s*\([^;\n]{0,120}?\^"));
static ENCODED: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(?:eval|new\s+Function)\s*\(\s*(?:(?:window\.)?atob\s*\(|String\.fromCharCode|Buffer\.from\s*\(|unescape\s*\()"));
static JS_FETCH: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\bhttps?['"]\s*\)\s*\.\s*(?:get|request)\s*\(|\bhttps?\.(?:get|request)\s*\(|\bPerformHttpRequest\s*\(|\bfetch\s*\(|\bnew\s+XMLHttpRequest\b"#));
static JS_FILE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(?:eval|new\s+Function|runIn(?:This|New)?Context)\s*\(\s*(?:[\w$]+\.)*(?:readFileSync|LoadResourceFile)\s*\("));
/// `require` takes any unknown extension for JS.
static JS_REQUIRE: LazyLock<Regex> = LazyLock::new(|| re(r#"\brequire\s*\(\s*['"][^'"\n]+\.(?:ttf|otf|woff2?|eot|png|jpe?g|gif|webp|ico|mp3|ogg|txt|log|dat)['"]"#));

static LUA_FETCH: LazyLock<Regex> = LazyLock::new(|| re(r"\bPerformHttpRequest\s*\("));
static LUA_EXEC: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:load|loadstring)\s*\("));
static LUA_FILE: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\bLoadResourceFile\s*\([^\n]{0,120}?\.(?:ttf|otf|woff2?|eot|png|jpe?g|gif|webp|ico|mp3|ogg|txt|log|dat)['"]"#));

static ESCAPED: LazyLock<Regex> = LazyLock::new(|| re(r#"["']((?:\\x[0-9A-Fa-f]{2}|\\u00[0-9A-Fa-f]{2}|\\\d{1,3}){4,})["']"#));
static PADDED_ENTRY: LazyLock<Regex> = LazyLock::new(|| re(r#"\S([ \t]{40,})['"][^'"\n]+\.(?:lua|js)"#));

static REMOTE_SCRIPT: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?i)<script\b[^>]*?\bsrc\s*=\s*["']?(?:https?:)?//([^/"'\s>:]+)|\.src\s*=\s*["'`](?:https?:)?//([^/"'`\s:]+)/[^"'`\s]*\.js\b"#));
static UNPINNED: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?i)<script\b[^>]*?\bsrc\s*=\s*["']?(?:https?:)?//(?:cdn\.jsdelivr\.net/npm|unpkg\.com)/(?:@[\w.-]+/)?[\w.-]+(?:@(?:latest|next|\d+))?["'/][^>]*>"#)
});
static SVG_SCRIPT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)<script\b"));
static IN_MEDIA: LazyLock<bytes::Regex> = LazyLock::new(|| {
    bytes(r#"(?-u)PerformHttpRequest|RegisterNetEvent|LoadResourceFile|String\.fromCharCode|\bchild_process\b|\beval\s*\(|\bloadstring\s*\(|\bnew\s+Function\s*\(|\brequire\s*\(\s*['"]"#)
});

const CDNS: [&str; 14] = [
    "cdnjs.cloudflare.com", "cdn.jsdelivr.net", "unpkg.com", "code.jquery.com", "ajax.googleapis.com", "ajax.aspnetcdn.com",
    "maxcdn.bootstrapcdn.com", "stackpath.bootstrapcdn.com", "netdna.bootstrapcdn.com", "use.fontawesome.com", "kit.fontawesome.com",
    "cdn.tailwindcss.com", "www.youtube.com", "cdn.socket.io",
];

const NEAR: usize = 1500;

pub(super) fn text(at: &At, listed_lua: bool, out: &mut Vec<Finding>) {
    use Severity::{Critical, High, Medium};
    let ext = ext(&at.file.path);
    let lua = ext == "lua" || runs_as(at.file, ".lua");
    if at.file.client && let Some(m) = UNPINNED.find_iter(at.source).find(|m| !m.as_str().contains("integrity")) {
        out.push(Finding { certain: false, ..at.finding("SEC-04", Severity::Low, m.start(), "sec04.unpinned_script") });
    }
    if let Some(m) = REPORTED.find(at.source) {
        out.push(Finding { certain: false, ..at.finding("SEC-04", High, m.start(), "sec04.reported") });
    }
    let mut add = |severity, byte: usize, key| out.push(at.finding("SEC-04", severity, byte, key));

    let patched = || at.source.find("RESOURCE_EXCLUDE").filter(|_| at.source.contains("isExcludedResource"));
    if let Some(byte) = KNOWN.find(at.source.as_bytes()).map(|m| m.start()).or_else(patched) {
        add(Critical, byte, "sec04.known");
    }
    if lua && at.source.starts_with("\x1bLua") {
        return add(High, 0, "sec04.bytecode");
    }
    if lua || CODE.contains(&ext.as_str()) {
        let names = || JS_NAMES.find_iter(at.source).nth(20);
        if let Some(m) = OBFUSCATOR.find(at.source).or_else(names) {
            add(Medium, m.start(), "sec04.obfuscator");
        }
    }
    if (lua || CODE.contains(&ext.as_str())) && let Some(byte) = padded(at.source) {
        add(High, byte, "sec04.offscreen");
    }
    if let Some(m) = ESCAPED.captures_iter(at.source).find(|c| telling(&unescape(&c[1]), lua)) {
        add(Critical, m.get(0).unwrap().start(), "sec04.hidden_call");
    }
    if lua {
        if !listed_lua && let Some(byte) = near(at.source, &LUA_FETCH, &LUA_EXEC) {
            add(Critical, byte, "sec04.remote_code");
        }
        if let Some(byte) = nested(at.source) {
            add(High, byte, "sec04.file_loader");
        } else if let Some(byte) = near(at.source, &LUA_FILE, &LUA_EXEC) {
            out.push(Finding { certain: false, ..at.finding("SEC-04", High, byte, "sec04.file_loader") });
        }
        return;
    }
    if let Some(byte) = near(at.source, &XOR, &EXEC).or_else(|| ENCODED.find(at.source).map(|m| m.start())) {
        add(Critical, byte, "sec04.js_loader");
    }
    let pattern = near(at.source, &JS_FETCH, &EXEC);
    if let Some(m) = JS_FILE.find_iter(at.source).find(|m| !reads_script(&at.source[m.end()..])).or_else(|| JS_REQUIRE.find(at.source).filter(|_| at.file.script && at.file.server)) {
        add(High, m.start(), "sec04.file_loader");
    }
    let mut found = Vec::new();
    let read = super::js::check(at, &mut found);
    if let Some(byte) = pattern.filter(|_| !found.iter().any(|f| f.detail == "sec04.js_remote_code")) {
        found.push(Finding { certain: false, ..at.finding("SEC-04", if read { Medium } else { High }, byte, "sec04.js_near") });
    }
    let same = |a: &Finding, b: &Finding| (a.rule, &a.resource, &a.file, a.line) == (b.rule, &b.resource, &b.file, b.line);
    found.retain(|f| !out.iter().any(|o| same(o, f) && (o.certain, o.severity) > (f.certain, f.severity)));
    out.retain(|o| !found.iter().any(|f| same(o, f)));
    out.append(&mut found);
    let mut add = |severity, byte: usize, key| out.push(at.finding("SEC-04", severity, byte, key));
    if at.file.client {
        let remote = REMOTE_SCRIPT.captures_iter(at.source).find(|c| {
            let host = c.get(1).or(c.get(2)).map_or("", |h| h.as_str()).to_ascii_lowercase();
            !CDNS.contains(&host.as_str()) && host.contains('.') && !host.starts_with("127.")
        });
        if let Some(m) = remote {
            add(Medium, m.get(0).unwrap().start(), "sec04.remote_script");
        }
        if ext == "svg" && let Some(m) = SVG_SCRIPT.find(at.source) {
            add(Medium, m.start(), "sec04.svg_script");
        }
    }
}

fn padded(source: &str) -> Option<usize> {
    let bytes = source.as_bytes();
    let (mut run, mut code) = (0, false);
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b' ' | b'\t' => run += 1,
            b'\n' | b'\r' => (run, code) = (0, false),
            _ if run >= if code { 120 } else { 200 } && source.is_char_boundary(i) && !comment(&source[i..]) => return Some(i),
            _ => (run, code) = (0, true),
        }
    }
    None
}

fn comment(text: &str) -> bool {
    text.starts_with("//") || (text.starts_with("--") && !text.starts_with("--["))
}

fn nested(source: &str) -> Option<usize> {
    LUA_FILE.find_iter(source).map(|m| m.start()).find(|&at| {
        let from = source.floor_char_boundary(at.saturating_sub(20));
        LUA_EXEC.find(&source[from..at]).is_some_and(|m| source[from + m.end()..at].trim().is_empty())
    })
}

/// A script by its own name is scanned like any other file, e.g. the loggers oxmysql loads.
fn reads_script(args: &str) -> bool {
    let line = args.lines().next().unwrap_or_default();
    [".js`", ".js'", ".js\""].iter().any(|end| line.contains(end))
}

fn near(source: &str, first: &Regex, exec: &Regex) -> Option<usize> {
    first.find_iter(source).find_map(|m| {
        let window = &source[m.end()..source.floor_char_boundary(m.end() + NEAR)];
        exec.find_iter(window).find(|e| ran(window, e)).map(|e| m.end() + e.start())
    })
}

pub(super) fn ran(window: &str, exec: &regex::Match) -> bool {
    let before = &window[..exec.start()];
    let global = ["window.", "global.", "globalThis.", "self."].iter().any(|g| before.ends_with(g));
    let method = before.ends_with(['.', ':']) && !global && !exec.as_str().starts_with("runIn");
    let rest = window[exec.end()..].trim_start().trim_start_matches(['"', '\'', '`']);
    !method && !rest.starts_with("return this")
}

fn unescape(raw: &str) -> String {
    raw.split('\\')
        .skip(1)
        .filter_map(|e| match e.strip_prefix('x').or(e.strip_prefix('u')) {
            Some(hex) => u8::from_str_radix(hex.get(hex.len().checked_sub(2)?..)?, 16).ok(),
            None => e.parse().ok(),
        })
        .map(char::from)
        .collect()
}

fn telling(text: &str, lua: bool) -> bool {
    const NAMES: [&str; 8] =
        ["PerformHttpRequest", "PerformHttpRequestInternalEx", "loadstring", "ExecuteCommand", "os.execute", "io.popen", "child_process", "runInThisContext"];
    NAMES.contains(&text) || (lua && (matches!(text, "load" | "assert") || text.starts_with("http://") || text.starts_with("https://")))
}

pub(super) fn manifest(at: &At, files: &[SourceFile], remote: &[(String, String)], out: &mut Vec<Finding>) {
    use Severity::{High, Low, Medium};
    let place = |path: &str| at.source.find(path.rsplit('/').next().unwrap_or(path)).unwrap_or(0);
    for file in files.iter().filter(|f| f.script) {
        let ext = ext(&file.path);
        if (runs_as(file, ".lua") || runs_as(file, ".js")) && !matches!(ext.as_str(), "lua" | "js" | "mjs" | "cjs") {
            out.push(at.finding("SEC-04", High, place(&file.path), "sec04.disguised_script"));
        } else if file.path.split('/').any(|part| part.starts_with('.') && !matches!(part, ".eslintrc.js" | ".prettierrc.js")) {
            out.push(at.finding("SEC-04", High, place(&file.path), "sec04.hidden_script"));
        } else if matches!(file.path.rsplit('/').next(), Some("yarn_builder.js" | "webpack_builder.js" | "babel_config.js")) && !matches!(at.resource, "yarn" | "webpack") {
            out.push(at.finding("SEC-04", High, place(&file.path), "sec04.stock_name"));
        }
    }
    if let Some(m) = PADDED_ENTRY.captures(at.source) {
        out.push(at.finding("SEC-04", High, m.get(1).unwrap().end(), "sec04.offscreen"));
    }
    if let Some(m) = KNOWN.find(at.source.as_bytes()) {
        out.push(at.finding("SEC-04", Severity::Critical, m.start(), "sec04.known"));
    }
    for (key, url) in remote {
        let severity = if key == "ui_page" { Medium } else { Low };
        out.push(at.finding("SEC-04", severity, at.source.find(url.as_str()).unwrap_or(0), "sec04.remote_ui"));
    }
}

pub fn is_media(path: &str) -> bool {
    let ext = ext(path);
    FONTS.contains(&ext.as_str()) || MEDIA.contains(&ext.as_str())
}

pub fn media(resource: &str, file: &SourceFile, bytes: &[u8], out: &mut Vec<Finding>) {
    use Severity::{Critical, Medium};
    let mut add = |severity, key: &str, from: usize| {
        let end = bytes.len().min(from + 200);
        let clean = |&b: &u8| if (b' '..=b'~').contains(&b) { char::from(b) } else { '·' };
        let snippet = bytes[from.min(end)..end].iter().map(clean).collect();
        out.push(Finding { rule: "SEC-04", severity, resource: resource.into(), dir: PathBuf::new(), file: file.path.clone(), line: 0, detail: key.into(), certain: severity >= Severity::High, entry: None, path: Vec::new(), start: 1, snippet });
    };
    if let Some(m) = IN_MEDIA.find(bytes).or_else(|| KNOWN.find(bytes)) {
        return add(Critical, "sec04.media_code", m.start());
    }
    if bytes.len() < 64 {
        return;
    }
    let font = FONTS.contains(&ext(&file.path).as_str());
    if !bytes.contains(&0) && let Ok(text) = std::str::from_utf8(bytes) {
        let start = text.trim_start_matches('\u{feff}').trim_start();
        if !start.starts_with("version https://git-lfs") && !start.starts_with('<') {
            add(Medium, "sec04.media_text", 0);
        }
    } else if font && !known_magic(bytes) {
        add(Medium, "sec04.media_unknown", 0);
    } else if let Some(end) = end_of(bytes)
        && bytes.len() > end + 256
        && bytes[end..].iter().any(|&b| b != 0)
    {
        add(Medium, "sec04.media_trailing", end);
    }
}

fn known_magic(b: &[u8]) -> bool {
    let starts = |m: &[u8]| b.starts_with(m);
    [&b"\0\x01\0\0"[..], b"OTTO", b"true", b"ttcf", b"wOFF", b"wOF2", b"\x89PNG", b"\xFF\xD8\xFF", b"GIF8", b"RIFF"].iter().any(|m| starts(m))
        || b.get(34..36) == Some(b"LP")
}

fn end_of(b: &[u8]) -> Option<usize> {
    let be32 = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    if b.starts_with(b"wOFF") || b.starts_with(b"wOF2") {
        return be32(8);
    }
    if b.starts_with(b"\x89PNG") {
        let mut at = 8usize;
        loop {
            let next = at.checked_add(be32(at)?)?.checked_add(12)?;
            if b.get(at + 4..at + 8)? == b"IEND" {
                return Some(next);
            }
            at = next;
        }
    }
    if b.starts_with(b"\0\x01\0\0") || b.starts_with(b"OTTO") || b.starts_with(b"true") {
        let tables = u16::from_be_bytes(b.get(4..6)?.try_into().ok()?) as usize;
        let mut end = 12 + tables * 16;
        for t in 0..tables {
            end = end.max(be32(12 + t * 16 + 8)?.checked_add(be32(12 + t * 16 + 12)?)?);
        }
        return Some(end.next_multiple_of(4));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(path: &str, bytes: &[u8]) -> Vec<String> {
        let file = SourceFile { path: path.into(), server: true, client: true, script: true, encrypted: false };
        let mut out = Vec::new();
        if is_media(path) {
            media("r", &file, bytes, &mut out);
        } else {
            text(&At { resource: "r", file: &file, source: std::str::from_utf8(bytes).unwrap() }, false, &mut out);
        }
        out.into_iter().map(|f| f.detail).collect()
    }

    fn font(len: u32) -> Vec<u8> {
        let mut b = b"\0\x01\0\0\0\x01\0\0\0\0\0\0glyf\0\0\0\0".to_vec();
        b.extend(28u32.to_be_bytes());
        b.extend(len.to_be_bytes());
        b.resize(28 + len as usize, 0);
        b
    }

    #[test]
    fn fonts_and_images() {
        assert_eq!(keys("a.ttf", &font(400)), [""; 0]);
        let with = |extra: &[u8]| [font(400), extra.to_vec()].concat();
        assert_eq!(keys("a.ttf", &with(&[7; 300])), ["sec04.media_trailing"]);
        assert_eq!(keys("a.ttf", &with(&[0; 300])), [""; 0]);
        assert_eq!(keys("a.ttf", &with(b"eval(x)")), ["sec04.media_code"]);
        assert_eq!(keys("a.woff2", "QUJD".repeat(40).as_bytes()), ["sec04.media_text"]);
        assert_eq!(keys("a.ttf", &[0, 9].repeat(100)), ["sec04.media_unknown"]);
        assert_eq!(keys("a.png", format!("version https://git-lfs.github.com/spec/v1\n{}", "a".repeat(64)).as_bytes()), [""; 0]);
        assert_eq!(keys("a.png", &[&b"\x89PNG\r\n\x1a\n"[..], &[0xFF; 80]].concat()), [""; 0]);
        assert_eq!(keys("a.ttf", &[&b"\0\x01\0\0\xFF\xFF"[..], &[0xFF; 80]].concat()), [""; 0]);
    }

    #[test]
    fn js_loaders() {
        assert_eq!(keys("a.js", b"for(i of a)s+=String.fromCharCode(i^k);eval(s)"), ["sec04.js_loader"]);
        assert_eq!(keys("a.js", b"eval(atob('x'))"), ["sec04.js_loader"]);
        assert_eq!(keys("a.js", b"require('https').get(u,r=>r.on('data',d=>eval(d)))"), ["sec04.js_remote_code"]);
        assert_eq!(keys("a.js", b"eval(fs.readFileSync('a.png','utf8'))"), ["sec04.file_loader"]);
        assert_eq!(keys("a.js", b"new Function(LoadResourceFile(r, `${name}.js`))()"), [""; 0]);
        assert_eq!(keys("a.js", b"fetch(u).then(t=>globalThis.eval(t))"), ["sec04.js_remote_code"]);
        assert_eq!(keys("a.js", b"fetch(u);var g=new Function(\"return this\")();redis.eval(s)"), [""; 0]);
        assert_eq!(keys("a.js", b"s+=String.fromCharCode(a[i]^k);return s"), [""; 0]);
    }

    #[test]
    fn hidden_names() {
        assert_eq!(unescape(r"\x6c\x6f\u0061\100"), "load");
        assert_eq!(keys("a.lua", br#"_G["\x6c\x6f\x61\x64"](x)"#), ["sec04.hidden_call"]);
        assert_eq!(keys("a.js", br#"w["\x6c\x6f\x61\x64"](x)"#), [""; 0]);
        assert_eq!(keys("a.lua", br#"x = "\226\156\147\226""#), [""; 0]);
        assert_eq!(keys("a.lua", b"load(LoadResourceFile(r, 'f/a.ttf'))()"), ["sec04.file_loader"]);
        assert_eq!(keys("a.lua", b"load(LoadResourceFile(r, 'a.lua'))()"), [""; 0]);
    }

    #[test]
    fn markers() {
        assert_eq!(keys("a.lua", b"\x1bLua\x54\0\x19"), ["sec04.bytecode"]);
        assert_eq!(keys("package.json", br#"{"dependencies":{"fivem-monitor":"^1.0.0"}}"#), ["sec04.known"]);
        assert_eq!(keys("a.lua", b"RESOURCE_EXCLUDE = {} function isExcludedResource() end"), ["sec04.known"]);
        assert_eq!(keys("a.lua", b"RESOURCE_EXCLUDE = {}"), [""; 0]);
        assert_eq!(keys("a.js", b"fetch('https://keyx.club/a')"), ["sec04.reported"]);
        assert_eq!(keys("a.lua", b"-- This file was protected using Luraph Obfuscator v14\nreturn 1"), ["sec04.obfuscator"]);
        assert_eq!(keys("a.js", "_0x12ab(_0x34cd);".repeat(12).as_bytes()), ["sec04.obfuscator"]);
        assert_eq!(keys("a.js", b"const _0x12ab = 1"), [""; 0]);
    }
}
