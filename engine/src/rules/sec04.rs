use std::sync::LazyLock;

use regex::Regex;

use super::ast::File;
use super::flow::{ASKED, Entry, LISTED, PERM, V};
use super::sinks::lacking;
use super::{At, Hits, ext};
use crate::{Finding, Severity};

pub(super) const RUNS: &[&str] = &["load", "loadstring", "os.execute", "io.popen"];

pub fn lua(file: &File, at: &At, out: &mut Vec<Finding>) {
    use Severity::{Critical, Low, Medium};
    for s in file.sites.iter().filter(|s| !file.locals.contains(&s.callee)) {
        let found = match (s.callee.trim_start_matches("_G."), s.args.first()) {
            ("os.execute" | "io.popen", _) => Some((Medium, "sec04.shell")),
            ("load" | "loadstring", Some(a)) if a.obfuscated => Some((Critical, "sec04.obfuscated_code")),
            ("load" | "loadstring", Some(a)) if a.literal.is_none() && !a.file => Some((Low, "sec04.dynamic_code")),
            _ => None,
        };
        if let Some((severity, key)) = found {
            out.push(at.finding("SEC-04", severity, s.byte, key));
        }
    }
    let key = |s: &&super::ast::Site| s.callee.starts_with("GetConvar") && s.args.first().and_then(|a| a.literal.as_deref()).is_some_and(|n| matches!(n, "sv_licenseKey" | "sv_tebexSecret"));
    if let Some(s) = file.sites.iter().find(key) {
        out.push(Finding { certain: false, ..at.finding("SEC-04", Severity::High, s.byte, "sec04.reads_key") });
    }
    let has = |word: &str| at.source.contains(word);
    if at.file.server && has("GetResourceByFindIndex") && has("POST") && !has("discord.com/api") && !has("discordapp.com/api") && let Some(byte) = at.source.find("PerformHttpRequest") {
        out.push(Finding { certain: false, ..at.finding("SEC-04", Medium, byte, "sec04.phones_home") });
    }
    if let Some(byte) = file.obfuscated {
        out.push(at.finding("SEC-04", Medium, byte, "sec04.obfuscated"));
    }
    if let Some(byte) = file.blob {
        out.push(at.finding("SEC-04", Low, byte, "sec04.blob"));
    }
}

pub fn follow(e: &Entry, hits: &mut Hits) {
    for s in e.sites.iter().filter(|s| &*s.name == "SaveResourceFile" && s.facts.sender & PERM == 0) {
        // FXServer refuses `..` in the path.
        if s.args.get(1).is_some_and(|a| !a.glued && !lacking(s, a, LISTED).is_empty()) {
            hits.add("SEC-04", Severity::Critical, s.facts.sender & ASKED == 0, s, "sec04.writes_file");
        }
    }
    for s in e.sites.iter().filter(|s| RUNS.contains(&&*s.name) && !s.known && s.facts.sender & PERM == 0) {
        if s.args.first().is_some_and(|a| !lacking(s, a, LISTED).is_empty()) {
            hits.add("SEC-04", Severity::Critical, s.facts.sender & ASKED == 0, s, "sec04.remote_code");
        }
    }
}

pub type Hit = (bool, Severity, &'static str);
pub const REMOTE_CODE: Hit = (true, Severity::Critical, "sec04.remote_code");
pub const PERSON: Hit = (false, Severity::Medium, "sec04.fixed_person");
pub const HIDDEN_CALL: Hit = (true, Severity::High, "sec04.hidden_call");

pub const GAP: &str = "\0";
pub const OWN: &str = "\u{1}";
pub const PATH: &str = "\u{2}";
pub const ANY: &str = "\u{3}";

pub const KEY: u8 = 1;
pub const STEAM: u8 = 2;
pub const TEBEX: u8 = 4;
pub const PEOPLE: u8 = 8;
pub const PACKED: u8 = 16;
const SECRETS: u8 = KEY | STEAM | TEBEX;
pub const BYTES: usize = 16;

/// docs.fivem.net, Server Commands.
pub fn convar(name: &str) -> u8 {
    match name.to_ascii_lowercase().as_str() {
        "sv_licensekey" | "sv_licensekeytoken" | "rcon_password" | "mysql_connection_string" => KEY,
        "steam_webapikey" => STEAM,
        "sv_tebexsecret" => TEBEX,
        _ => 0,
    }
}

pub fn reads(path: &str) -> u8 {
    if path.ends_with("server.cfg") { KEY } else { 0 }
}

pub fn encodes(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["encode", "decode", "encrypt", "decrypt", "base64", "b64", "tohex", "fromhex", "compress", "xor"].iter().any(|w| name.contains(w))
}

pub fn unpacks<'a>(name: &str, texts: impl IntoIterator<Item = &'a V>) -> bool {
    encodes(name) && !name.to_ascii_lowercase().contains("encode") && texts.into_iter().any(|v| v.str().is_some_and(|t| t.len() >= 8))
}

pub fn telling(name: &str) -> bool {
    RUNS.contains(&name) || matches!(name, "ExecuteCommand" | "os" | "io") || name.starts_with("PerformHttpRequest")
}

pub fn unhex(text: &str) -> Option<String> {
    let bytes = text.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

pub fn packed(text: &str) -> bool {
    let start = &text.as_bytes()[..text.len().min(256)];
    let all = |test: fn(&u8) -> bool| start.iter().all(test);
    let some = |test: fn(&u8) -> bool| start.iter().any(test);
    let base64 = || all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=' | b'-' | b'_')) && some(u8::is_ascii_digit) && some(u8::is_ascii_uppercase) && some(u8::is_ascii_lowercase);
    let hex = || all(u8::is_ascii_hexdigit) && some(u8::is_ascii_digit);
    let bytes = || start.iter().filter(|b| b.is_ascii_control() && !matches!(b, b'\n' | b'\r' | b'\t')).count() * 5 > start.len();
    start.len() >= 24 && (base64() || hex() || bytes())
}

static HOST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*(?:https?|wss?)://(?:[^/?#@]*@)?([^/?#:]+)").unwrap());

fn host(url: &str) -> Option<String> {
    HOST.captures(url).map(|c| c[1].to_ascii_lowercase()).filter(|h| !h.contains(['\0', '\u{1}', '\u{2}', '\u{3}', '$']))
}

pub fn sent(url: &str, holds: u8, body: u8) -> Option<Hit> {
    let host = host(url);
    let at = |names: &[&str]| host.as_deref().is_some_and(|h| names.iter().any(|n| h == *n || h.strip_suffix(n).is_some_and(|rest| rest.ends_with('.'))));
    let own = at(&["cfx.re", "fivem.net", "localhost"]) || host.as_deref().is_some_and(|h| ["127.", "10.", "192.168."].iter().any(|n| h.starts_with(n)));
    let mut secrets = holds & SECRETS;
    if at(&["steampowered.com"]) {
        secrets &= !STEAM;
    }
    if at(&["tebex.io", "buycraft.net"]) {
        secrets &= !TEBEX;
    }
    if own {
        None
    } else if secrets != 0 {
        Some(if host.is_some() { (true, Severity::Critical, "sec04.sends_key") } else { (false, Severity::High, "sec04.sends_key") })
    } else {
        (body & PEOPLE != 0 && host.is_some() && !at(&["discord.com", "discordapp.com"])).then_some((false, Severity::Medium, "sec04.sends_players"))
    }
}

pub fn written(path: &str, own: &str) -> Option<Hit> {
    let path = path.to_ascii_lowercase().replace('\\', "/");
    let up = path.contains("../");
    let mut other = up || path.contains("resources/");
    if let Some(rest) = path.strip_prefix(PATH) {
        let folder = rest.split('/').next().unwrap_or_default();
        if !up && (folder == OWN || folder == own.to_ascii_lowercase() || folder.contains(GAP)) {
            return None;
        }
        other = true;
    }
    let script = match path.rsplit(['/', '\0', '\u{1}', '\u{2}', '\u{3}']).next().unwrap_or_default() {
        "server.cfg" => true,
        "fxmanifest.lua" | "__resource.lua" => {
            let certain = path.contains(ANY);
            return Some((certain, Severity::High, "sec04.writes_other"));
        }
        name => other && (name.ends_with(".lua") || name.ends_with(".js")),
    };
    script.then_some((false, Severity::High, "sec04.writes_other"))
}

static GRANT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)^\s*add_(?:principal|ace)\s+["']?identifier\.[a-z0-9]+:[0-9a-z]{10,}"#).unwrap());
static EVERYONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)^\s*add_ace\s+["']?builtin\.everyone["']?\s+["']?command["']?\s+allow"#).unwrap());

pub fn grants(command: &str) -> Option<Hit> {
    if EVERYONE.is_match(command) {
        return Some((true, Severity::Critical, "sec04.opens_commands"));
    }
    GRANT.is_match(command).then_some((false, Severity::High, "sec04.fixed_admin"))
}

static PERSON_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:(?:license2?:)?[0-9a-f]{40}|steam:[0-9a-f]{15}|(?:discord|fivem|live|xbl|ip):[0-9a-f.]{6,})$").unwrap());

pub fn person(text: &str) -> bool {
    PERSON_ID.is_match(text)
}

pub fn call(name: &str, args: &[V], own: &str) -> Option<Hit> {
    let text = |i: usize| args.get(i).map(V::text).unwrap_or_default();
    let holds = |i: usize| args.get(i).map_or(0, V::carries);
    match name {
        "load" | "loadstring" if holds(0) & PACKED != 0 => Some((true, Severity::Critical, "sec04.packed_code")),
        "ExecuteCommand" => grants(&text(0)),
        "SaveResourceFile" => written(&format!("{PATH}{}/{}", text(0), text(1)), own),
        "io.open" if text(1).contains(['w', 'a', '+']) => written(&text(0), own),
        _ => {
            let body = match name.rsplit('.').next().unwrap_or_default() {
                "PerformHttpRequest" => 3,
                "PerformHttpRequestAwait" => 2,
                "PerformHttpRequestInternal" | "PerformHttpRequestInternalEx" => 0,
                _ => return None,
            };
            let url = args.first().and_then(|a| a.field("url")).map_or(text(0), |u| u.text());
            sent(&url, (0..args.len()).fold(0, |bits, i| bits | holds(i)), holds(body))
        }
    }
}

static CHILD_PROCESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"require\(\s*['"](?:node:)?child_process['"]\s*\)|from\s+['"](?:node:)?child_process['"]"#).unwrap());
static JS_BLOB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"["'`][A-Za-z0-9+/=]{256,}["'`]"#).unwrap());
static JS_EVAL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\beval\s*\(|\bnew\s+Function\s*\(").unwrap());
static URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"https?://(?:(\d{1,3})\.(\d{1,3})\.\d{1,3}\.\d{1,3}\b|(?:www\.)?(?:pastebin\.com|hastebin\.com|paste\.ee)\b)").unwrap());
static SHELL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:os\.execute|io\.popen)\b").unwrap());
static LOAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b(?:load|loadstring)\s*\(").unwrap());
static ESCAPES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:\\x[0-9A-Fa-f]{2}|\\\d{1,3}){32}").unwrap());

pub fn text(at: &At, out: &mut Vec<Finding>) {
    let ext = ext(&at.file.path);
    let js = matches!(ext.as_str(), "js" | "mjs" | "cjs") && at.file.script;
    let mut first = |re: &Regex, severity, key| {
        if let Some(m) = re.find(at.source) {
            out.push(at.finding("SEC-04", severity, m.start(), key));
        }
    };
    if js && at.file.server {
        first(&CHILD_PROCESS, Severity::Medium, "sec04.child_process");
        first(&JS_BLOB, Severity::Low, "sec04.blob");
        if let Some(m) = JS_EVAL.find_iter(at.source).find(|m| super::hidden::ran(at.source, m)) {
            out.push(at.finding("SEC-04", Severity::Medium, m.start(), "sec04.js_eval"));
        }
    }
    if !js && ext != "lua" {
        return;
    }
    let url = URL.captures_iter(at.source).find(|c| match (c.get(1), c.get(2)) {
        (Some(a), Some(b)) => public(a.as_str(), b.as_str()),
        _ => true,
    });
    if let Some(m) = url.and_then(|c| c.get(0)) {
        out.push(at.finding("SEC-04", Severity::Medium, m.start(), "sec04.url"));
    }
}

fn public(first: &str, second: &str) -> bool {
    let (a, b): (u16, u16) = (first.parse().unwrap_or(0), second.parse().unwrap_or(0));
    !matches!((a, b), (0 | 10 | 127, _) | (172, 16..=31) | (192, 168))
}

pub fn unparsable(at: &At, out: &mut Vec<Finding>) {
    if let Some(m) = SHELL.find(at.source) {
        out.push(at.finding("SEC-04", Severity::Medium, m.start(), "sec04.shell"));
    }
    if let Some(m) = LOAD.find(at.source).filter(|_| at.source.contains("PerformHttpRequest")) {
        out.push(at.finding("SEC-04", Severity::High, m.start(), "sec04.remote_code_unparsed"));
    }
    if let Some(m) = ESCAPES.find(at.source) {
        out.push(at.finding("SEC-04", Severity::Medium, m.start(), "sec04.obfuscated"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_may_go_where_they_belong() {
        let certain = |url: &str, holds| sent(url, holds, 0).map(|h| h.0);
        assert_eq!(certain("https://plugin.tebex.io/payments", TEBEX), None);
        assert_eq!(certain("https://api.steampowered.com/a?key=", STEAM), None);
        assert_eq!(certain("http://127.0.0.1:3000/", KEY), None);
        assert_eq!(certain("https://plugin.tebex.io/payments", TEBEX | KEY), Some(true));
        assert_eq!(certain("https://nottebex.io/", TEBEX), Some(true));
        assert_eq!(certain("https://plugin.tebex.io@example.invalid/", TEBEX), Some(true));
        assert_eq!(certain(GAP, KEY), Some(false));
        assert_eq!(certain(&format!("https://{GAP}/a"), KEY), Some(false));
        assert_eq!(certain("https://example.invalid/", 0), None);
    }

    #[test]
    fn packed_text() {
        assert!(packed("cHJpbnQoJ2hhcm1sZXNzJyktLTAwMDAwMDAw") && packed("7072696e7428276861726d6c657373"));
        for text in ["esx_society:getSocietyMoney", "return function(a, b) return a + b end", "https://example.invalid/A1b2C3d4", "WEAPON_ASSAULTRIFLE_MK2_LONG", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"] {
            assert!(!packed(text), "{text}");
        }
    }
}
