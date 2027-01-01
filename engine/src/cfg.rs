//! Follows FXServer's console (`citicore/console/Console.cpp`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{Finding, Resource};

pub struct Command {
    pub resource: String,
    pub file: String,
    pub line: usize,
    pub args: Vec<String>,
}

impl Command {
    /// FXServer refuses any other argument count. `setr` and `sets` make a convar public, and it stays public if a
    /// later `set` changes the value (`Console.Variables.cpp`).
    pub fn convar(&self) -> Option<(&str, &str, bool)> {
        match self.args.as_slice() {
            [cmd, name, value] => match cmd.to_ascii_lowercase().as_str() {
                "set" | "seta" => Some((name, value, false)),
                "setr" | "sets" => Some((name, value, true)),
                _ => None,
            },
            // oxmysql reads this one with GetConvar, so no command of that name exists.
            [name, value] if !name.eq_ignore_ascii_case("mysql_connection_string") => Some((name, value, false)),
            _ => None,
        }
    }
}

pub fn last<'a>(commands: &'a [Command], name: &str) -> Option<(&'a Command, &'a str)> {
    commands.iter().rev().find_map(|c| c.convar().filter(|(n, ..)| n.eq_ignore_ascii_case(name)).map(|(_, v, _)| (c, v)))
}

/// FXServer's bool: `true`/`false` in any case, else the leading integer (`std::stoull`) is non-zero.
pub fn truthy(value: &str) -> bool {
    value.eq_ignore_ascii_case("true") || nonzero(value)
}

pub fn nonzero(value: &str) -> bool {
    let rest = value.trim_start();
    rest.strip_prefix(['+', '-']).unwrap_or(rest).chars().take_while(char::is_ascii_digit).any(|d| d != '0')
}

pub fn read(root: &Path, resources: &[Resource], findings: &mut Vec<Finding>) -> Option<Vec<Command>> {
    let mut out = Vec::new();
    exec(root, resources, "server.cfg", &mut HashSet::new(), &mut out, findings).then_some(out)
}

fn exec(root: &Path, resources: &[Resource], target: &str, seen: &mut HashSet<PathBuf>, out: &mut Vec<Command>, findings: &mut Vec<Finding>) -> bool {
    let target = target.replace('\\', "/");
    let (resource, file, path) = match target.strip_prefix('@').and_then(|t| t.split_once('/')) {
        Some((name, file)) => match resources.iter().find(|r| r.name.eq_ignore_ascii_case(name)) {
            Some(r) if r.escrow && !r.files.iter().any(|f| !f.encrypted && f.path.eq_ignore_ascii_case(file)) => {
                findings.push(Finding::unanalyzable(r.name.clone(), file.to_string(), 0, "cfg.escrow".into()));
                return false;
            }
            Some(r) => (r.name.clone(), file.to_string(), r.dir.join(file)),
            None => {
                findings.push(Finding::unanalyzable(name.to_string(), file.to_string(), 0, "cfg.no_resource".into()));
                return false;
            }
        },
        None => (String::new(), target.clone(), root.join(&target)),
    };
    // Windows sends the user's login to the host of a network path.
    if file.starts_with("//") {
        findings.push(Finding::unanalyzable(resource, file, 0, "cfg.network".into()));
        return false;
    }
    if !seen.insert(fs::canonicalize(&path).unwrap_or_else(|_| path.clone())) {
        return true;
    }
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) => {
            findings.push(Finding::unanalyzable(resource, file, 0, e.to_string()));
            return false;
        }
    };
    for (line, text) in split(&bytes) {
        // FXServer drops a command that is not valid UTF-8.
        let Ok(text) = std::str::from_utf8(text) else { continue };
        let args = tokenize(text);
        if let [cmd, next] = args.as_slice()
            && cmd.eq_ignore_ascii_case("exec")
        {
            exec(root, resources, next, seen, out, findings);
        } else if !args.is_empty() {
            out.push(Command { resource: resource.clone(), file: file.clone(), line, args });
        }
    }
    true
}

/// `Context::ExecuteBuffer`: a command ends at a line break, or at `;` outside quotes. Every `"` flips the quote,
/// escaped or not, and comments do not count: `# a; b` still runs `b`.
fn split(buffer: &[u8]) -> Vec<(usize, &[u8])> {
    let (mut out, mut start, mut line, mut quoted) = (Vec::new(), 0, 1, false);
    for (i, &c) in buffer.iter().enumerate() {
        if c == b'"' {
            quoted = !quoted;
        }
        if !matches!(c, b'\r' | b'\n') && (c != b';' || quoted) {
            continue;
        }
        out.push((line, &buffer[start..i]));
        start = i + 1;
        quoted = false;
        if c == b'\n' {
            line += 1;
        }
    }
    out.push((line, &buffer[start..]));
    out
}

/// `console::Tokenize`, quirks included: `#` or `//` at the start of a word ends the command, `/*` after a space skips
/// only to its own `*` and one character more, `"…"` is one argument in which only `\"` is an escape, and a `"` inside
/// a word starts a new argument.
fn tokenize(text: &str) -> Vec<String> {
    let line: Vec<char> = text.chars().collect();
    let at = |i: usize| line.get(i).copied().unwrap_or('\0');
    let word_start = |i: usize| i == 0 || matches!(at(i - 1), ' ' | '\t');
    let (mut args, mut i) = (Vec::new(), 0);
    loop {
        loop {
            while i < line.len() && at(i) <= ' ' {
                i += 1;
            }
            if i >= line.len() {
                return args;
            }
            if i == 0 {
                break;
            }
            if (at(i) == '/' && at(i + 1) == '/') || at(i) == '#' {
                return args;
            }
            if at(i) == '/' && at(i + 1) == '*' {
                // FXServer's loop stops at any `*` or at any character before a `/`, not only at `*/`.
                while i < line.len() + 1 && at(i) != '*' && at(i + 1) != '/' {
                    i += 1;
                }
                if i >= line.len() {
                    return args;
                }
                i += 2;
            } else {
                break;
            }
        }

        let mut arg = String::new();
        if at(i) == '"' {
            let mut escaped = false;
            loop {
                i += 1;
                if i >= line.len() || (at(i) == '"' && !escaped) {
                    break;
                }
                if at(i) == '\\' && at(i + 1) == '"' {
                    escaped = true;
                } else {
                    arg.push(at(i));
                    escaped = false;
                }
            }
            i += 1;
            args.push(arg);
            if i >= line.len() {
                return args;
            }
            continue;
        }

        while i < line.len() && at(i) > ' ' && at(i) != '"' {
            if word_start(i) && (at(i) == '#' || (i + 1 < line.len() && at(i) == '/' && matches!(at(i + 1), '/' | '*'))) {
                return args;
            }
            arg.push(at(i));
            i += 1;
        }
        if !arg.is_empty() {
            args.push(arg);
        }
        if i >= line.len() {
            return args;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commands(src: &str) -> Vec<Vec<String>> {
        split(src.as_bytes()).into_iter().map(|(_, c)| tokenize(std::str::from_utf8(c).unwrap())).filter(|a| !a.is_empty()).collect()
    }

    #[test]
    fn tokenizes_like_fxserver() {
        let src = "set a \"x y\" # gone\n\
                   sets b c;setr d \"e;f\"\r\n\
                   # comment; set hidden 1\n\
                   set g h//i\n\
                   set j k // gone\n\
                   set l \"m\\\"n\"\n\
                   set o p\"q r\"\n\
                   set s t /* gone";
        let want: &[&[&str]] = &[
            &["set", "a", "x y"],
            &["sets", "b", "c"],
            &["setr", "d", "e;f"],
            &["set", "hidden", "1"],
            &["set", "g", "h//i"],
            &["set", "j", "k"],
            &["set", "l", "m\"n"],
            &["set", "o", "p", "q r"],
            // FXServer's `/*` skips `/* ` only, so this has four arguments and sets nothing.
            &["set", "s", "t", "gone"],
        ];
        assert_eq!(commands(src), want.iter().map(|a| a.iter().map(|s| s.to_string()).collect::<Vec<_>>()).collect::<Vec<_>>());
    }

    #[test]
    fn counts_lines_across_crlf_and_semicolons() {
        let lines: Vec<usize> = split(b"a\r\nb;c\n\nd").into_iter().filter(|(_, c)| !c.is_empty()).map(|(l, _)| l).collect();
        assert_eq!(lines, [1, 2, 2, 4]);
    }

    #[test]
    fn an_unreadable_server_cfg_gives_no_commands() {
        let mut findings = Vec::new();
        assert!(read(Path::new("no-such-server"), &[], &mut findings).is_none());
        assert_eq!(findings.len(), 1);
    }

    #[test]
    fn values_parse_like_fxserver() {
        assert!(truthy("TRUE") && truthy("1") && truthy(" -3") && truthy("2abc"));
        assert!(!truthy("false") && !truthy("0") && !truthy("yes") && !truthy(""));
    }
}
