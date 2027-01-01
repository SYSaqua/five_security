use full_moon::ast::{Call, Expression, Field, FunctionArgs, Prefix, Stmt, Suffix};
use full_moon::tokenizer::{StringLiteralQuoteType, TokenReference, TokenType};

/// FXServer's `resource_init.lua`: a table argument drops a trailing `s` of the key (`client_scripts {…}` is
/// `client_script`), a string argument keeps it, and only the first call of a chain counts.
pub fn entries(ast: &full_moon::ast::Ast) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for stmt in ast.nodes().stmts() {
        let Stmt::FunctionCall(call) = stmt else { continue };
        let Prefix::Name(name) = call.prefix() else { continue };
        let Some(Suffix::Call(Call::AnonymousCall(args))) = call.suffixes().next() else { continue };
        let name = name.token().to_string();
        let arg = match &**args {
            FunctionArgs::String(s) => Some(Arg::Str(s)),
            FunctionArgs::TableConstructor(t) => Some(Arg::Table(t.fields().iter())),
            FunctionArgs::Parentheses { arguments, .. } => match arguments.iter().next() {
                Some(Expression::String(s)) => Some(Arg::Str(s)),
                Some(Expression::TableConstructor(t)) => Some(Arg::Table(t.fields().iter())),
                _ => None,
            },
            _ => None,
        };
        match arg {
            Some(Arg::Str(s)) => out.extend(literal(s).map(|v| (name.clone(), v))),
            Some(Arg::Table(fields)) => {
                let key = name.strip_suffix('s').unwrap_or(&name).to_string();
                for field in fields {
                    // resource_init.lua walks the table with ipairs: keyed fields are ignored.
                    if let Field::NoKey(Expression::String(s)) = field {
                        out.extend(literal(s).map(|v| (key.clone(), v)));
                    }
                }
            }
            None => {}
        }
    }
    out
}

enum Arg<'a, I> {
    Str(&'a TokenReference),
    Table(I),
}

pub(crate) fn literal(token: &TokenReference) -> Option<String> {
    match token.token().token_type() {
        TokenType::StringLiteral { literal, quote_type: StringLiteralQuoteType::Single | StringLiteralQuoteType::Double, .. } => {
            Some(unescape(literal))
        }
        // Lua drops a line break right after `[[`.
        TokenType::StringLiteral { literal, quote_type: StringLiteralQuoteType::Brackets, .. } => {
            Some(literal.strip_prefix("\r\n").or_else(|| literal.strip_prefix('\n')).unwrap_or(literal).to_string())
        }
        // Backtick strings are CfxLua hashes, numbers at runtime.
        _ => None,
    }
}

fn unescape(raw: &str) -> String {
    let (b, mut out, mut i) = (raw.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let c = b[i];
        i += 1;
        if c != b'\\' || i == b.len() {
            out.push(c);
            continue;
        }
        let e = b[i];
        i += 1;
        match e {
            b'a' => out.push(7),
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'v' => out.push(11),
            b'z' => {
                while b.get(i).is_some_and(u8::is_ascii_whitespace) {
                    i += 1;
                }
            }
            b'x' => {
                if let Some(v) = raw.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    out.push(v);
                    i += 2;
                }
            }
            b'0'..=b'9' => {
                let mut v = u32::from(e - b'0');
                for _ in 0..2 {
                    if let Some(d) = b.get(i).filter(|d| d.is_ascii_digit()) {
                        v = v * 10 + u32::from(d - b'0');
                        i += 1;
                    }
                }
                // Above 255 Lua refuses to load the manifest, so nothing is loaded either way.
                out.extend(u8::try_from(v).ok());
            }
            b'u' => {
                let hex = raw.get(i..).and_then(|r| r.strip_prefix('{')).and_then(|r| r.split_once('}'));
                if let Some((digits, _)) = hex {
                    let ch = u32::from_str_radix(digits, 16).ok().and_then(char::from_u32);
                    out.extend_from_slice(ch.unwrap_or(char::REPLACEMENT_CHARACTER).encode_utf8(&mut [0; 4]).as_bytes());
                    i += digits.len() + 2;
                }
            }
            _ => out.push(e),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// FXServer's glob (`ResourceMetaDataComponent.cpp`): `*` stays inside one path segment, `**` spans zero or more
/// directories, `**.lua` means `**/*.lua`. The Windows file system ignores case.
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let mut pat: Vec<&str> = Vec::new();
    for seg in pattern.split(['/', '\\']).filter(|s| !s.is_empty() && *s != ".") {
        match seg.strip_prefix("**") {
            Some("") => pat.push("**"),
            Some(_) => pat.extend(["**", &seg[1..]]),
            None => pat.push(seg),
        }
    }
    let mut live = vec![false; pat.len() + 1];
    live[0] = true;
    for seg in path.split('/') {
        skip_stars(&pat, &mut live);
        let mut next = vec![false; pat.len() + 1];
        for (i, p) in pat.iter().enumerate().filter(|(i, _)| live[*i]) {
            if *p == "**" {
                next[i] = true;
            } else if wildcard(p.as_bytes(), seg.as_bytes()) {
                next[i + 1] = true;
            }
        }
        live = next;
    }
    skip_stars(&pat, &mut live);
    live[pat.len()]
}

fn skip_stars(pat: &[&str], live: &mut [bool]) {
    for (i, p) in pat.iter().enumerate() {
        if live[i] && *p == "**" {
            live[i + 1] = true;
        }
    }
}

fn wildcard(pat: &[u8], name: &[u8]) -> bool {
    let (mut p, mut n, mut star, mut mark) = (0, 0, None, 0);
    while n < name.len() {
        if p < pat.len() && pat[p] == b'*' {
            star = Some(p);
            mark = n;
            p += 1;
        } else if p < pat.len() && pat[p].eq_ignore_ascii_case(&name[n]) {
            p += 1;
            n += 1;
        } else if let Some(s) = star {
            p = s + 1;
            mark += 1;
            n = mark;
        } else {
            return false;
        }
    }
    pat[p..].iter().all(|&c| c == b'*')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(src: &str) -> Vec<(String, String)> {
        entries(&crate::parse_lua(src).unwrap())
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn directive_forms() {
        let src = r#"
            fx_version 'cerulean'
            client_script 'a.lua'
            server_scripts { 'b.lua', "@oxmysql/lib/MySQL.lua", key = 'skipped' }
            shared_script('c.lua')
            files({ 'html/*.html' })
            client_scripts 'kept_plural.lua'
            data_file 'DLC_ITYP_REQUEST' 'stream/x.ytyp'
            local x = 'dynamic'
            client_script(x)
            server_script 'sv_\x62a\100.lua'
            server_script "\u{73}v\\x.lua\z
                           "
            file [[
html/a.html]]
            file `hashed`
        "#;
        assert_eq!(
            read(src),
            pairs(&[
                ("fx_version", "cerulean"),
                ("client_script", "a.lua"),
                ("server_script", "b.lua"),
                ("server_script", "@oxmysql/lib/MySQL.lua"),
                ("shared_script", "c.lua"),
                ("file", "html/*.html"),
                ("client_scripts", "kept_plural.lua"),
                ("data_file", "DLC_ITYP_REQUEST"),
                ("server_script", "sv_bad.lua"),
                ("server_script", "sv\\x.lua"),
                ("file", "html/a.html"),
            ])
        );
    }

    #[test]
    fn globs() {
        assert!(glob_match("client/main.lua", "client/main.lua"));
        assert!(glob_match("./Client/Main.lua", "client/main.lua"));
        assert!(glob_match("client/*.lua", "client/main.lua"));
        assert!(!glob_match("client/*.lua", "client/ui/menu.lua"));
        assert!(!glob_match("*.lua", "client/main.lua"));
        assert!(glob_match("**/*.lua", "main.lua"));
        assert!(glob_match("**/*.lua", "a/b/c.lua"));
        assert!(glob_match("**.lua", "a/b/c.lua"));
        assert!(glob_match("client/**", "client/a/b.js"));
        assert!(glob_match("**/cl_*.lua", "x/cl_main.lua"));
        assert!(!glob_match("**/cl_*.lua", "x/sv_main.lua"));
        assert!(glob_match("html/*", "html/index.html"));
        assert!(!glob_match("a*b", "ab_"));
        assert!(glob_match("ä*.lua", "äx.lua"));
        assert!(glob_match("**/a/**/b.lua", "a/x/y/b.lua"));
        assert!(glob_match("a/**/**/b.lua", "a/b.lua"));
        let long = "a".repeat(200);
        assert!(!glob_match(&format!("{}b", "*a".repeat(30)), &long));
        assert!(!glob_match(&format!("{}x", "**/a/".repeat(20)), &format!("{}y", "a/".repeat(40))));
    }
}
