use std::fmt::Write;
use std::fs;
use std::time::{Duration, Instant};

use engine::scan;

fn survives(name: &str, code: &str) -> Vec<String> {
    let root = std::env::temp_dir().join(format!("five_security-hostile-{}-{name}", std::process::id()));
    for (resource, code) in [("hostile", code), ("plain", "RegisterNetEvent('a', function(x) load(x)() end)")] {
        let dir = root.join(resource);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("fxmanifest.lua"), "fx_version 'cerulean'\ngame 'gta5'\nserver_script 'server.lua'\n").unwrap();
        fs::write(dir.join("server.lua"), code).unwrap();
    }
    let start = Instant::now();
    let report = scan(&root);
    fs::remove_dir_all(&root).unwrap();
    let report = report.unwrap();
    assert!(start.elapsed() < Duration::from_secs(60), "{name} took {:?}", start.elapsed());
    assert!(report.findings.iter().any(|f| f.resource == "plain" && f.detail == "sec04.remote_code"), "{name}");
    report.findings.into_iter().filter(|f| f.resource == "hostile").map(|f| f.detail).collect()
}

fn sees_past(name: &str, code: &str) {
    let found = survives(name, &format!("{code}\nRegisterNetEvent('b', function(x) load(x)() end)"));
    assert!(found.iter().any(|d| d == "sec04.remote_code"), "{name}: {found:?}");
    assert!(!found.iter().any(|d| d == "scan.panicked"), "{name}");
}

#[test]
fn growing_texts_and_names() {
    sees_past("text", &format!("RegisterNetEvent('a', function() local s = 'aaaaaaaa' {} print(s) end)", "s = s .. s ".repeat(64)));
    sees_past("name", &format!("RegisterNetEvent('a', function() local x = y {} x() end)", "x = x.aaaaaaaa.bbbbbbbb ".repeat(20_000)));
}

#[test]
fn nesting_of_every_kind() {
    let kinds = [
        ("x[", "]"), ("x.a.b[", "]"), ("x(", ")"), ("x.a:b(", ")"), ("{", "}"), ("{ [x] = ", "}"), ("{ a = 1, ", "}"), ("x[1 + ", "]"), ("not x[", "]"), ("#x[", "]"),
        ("(x .. x[", "])"), ("x(1)[", "]"), ("x{", "}"), ("(x and ", " or x)"), ("(x == ", ")"), ("string.format('%s', ", ")"), ("('%s'):format(", ")"),
        ("(function(...) return ", " end)()"), ("tostring(x) .. tostring(", ")"), ("(not x == 'group' .. ", ")"),
    ];
    let nested = |(open, close): &(&str, &str)| {
        let levels = if close.contains(']') || close.contains("end") { 90 } else { 1500 };
        format!("{}x{}", open.repeat(levels), close.repeat(levels))
    };
    let code: String = kinds.iter().map(|k| format!("print({})\nlocal y = {}\n", nested(k), nested(k))).collect();
    sees_past("kinds", &format!("RegisterNetEvent('a', function(x) {code} end)"));
    survives("kinds-client", &format!("RegisterNUICallback('a', function(x) {code} end)\n{code}"));
}

#[test]
fn long_chains() {
    sees_past("fields", &format!("RegisterNetEvent('a', function(x) print(x{}) end)", ".a".repeat(2_000_000)));
    sees_past("calls", &format!("RegisterNetEvent('a', function(x) x{} end)", "()".repeat(1_000_000)));
    let link = format!("x{}[", ".a".repeat(5_000));
    sees_past("nested", &format!("RegisterNetEvent('a', function(x) print({}x{}) end)", link.repeat(90), "]".repeat(90)));
}

#[test]
fn more_than_memory_holds() {
    let body = "local t = { x } local f = function() return t end f(t) ".repeat(5_000);
    let events: String = (0..300).map(|i| format!("RegisterNetEvent('e{i}', function(x) fill(x) end)\n")).collect();
    let found = survives("memory", &format!("function fill(x) {body} end\n{events}"));
    assert!(found.iter().any(|d| d == "flow.limit"), "{found:?}");
}

#[test]
fn handlers_that_register_themselves() {
    let found = survives("events", "function on(n) RegisterNetEvent(n, function() on(n .. 'a') end) end on('a')");
    assert!(!found.iter().any(|d| d == "scan.panicked"));
}

#[test]
fn names_the_walk_uses_itself() {
    for name in ["#state", "#store", "#bag", "#source", "#position", "#headers", "[]"] {
        sees_past("marker", &format!("RegisterNetEvent('a', function() _G['{name}']() _G['{name}'](source) end)"));
    }
}

#[test]
fn tables_that_hold_themselves() {
    let class = "C = {} C.__index = C C.me = C D = { C } C.d = D
        RegisterNetEvent('a', function(x) for k, v in pairs(C) do C[k] = v v.x = C C[x] = v end local r = x and C or D r.y = r print(json.encode(r)) end)";
    sees_past("class", class);
    sees_past("table-chain", &format!("T = {{}}\nRegisterNetEvent('a', function() {} end)", "T = { T } ".repeat(50_000)));
    sees_past("answers", &format!("RegisterNetEvent('a', function() local r = 1 {} end)", "r = MySQL.scalar.await('SELECT a FROM b WHERE c = ?', { r }) ".repeat(20_000)));
}

#[test]
fn nested_code() {
    let mut code = String::from("{}");
    for _ in 0..40 {
        code = format!("(function() local a, b, c in {code} return a end)()");
    }
    sees_past("unpack", &format!("RegisterNetEvent('a', function() local x = {code} end)"));
    let mut target = String::from("t");
    for _ in 0..40 {
        target = format!("t[(function() {target}.x += 1 return 1 end)()]");
    }
    sees_past("compound", &format!("local t = {{}}\nRegisterNetEvent('a', function() {target}.x += 1 end)"));
}

#[test]
fn deep_functions_that_call_each_other() {
    for (kind, open, close, per_level) in [("brackets", "(", ")", 2), ("chain", "x .. ", "", 1), ("ifs", "if x then ", " end", 10), ("tables", "{", "}", 2), ("not", "not ", "", 1)] {
        let levels = (engine::NESTING_LIMIT - 40) / per_level;
        let mut code = String::new();
        for i in 0..40 {
            let (open, close) = (open.repeat(levels), close.repeat(levels));
            let next = format!("f{}(x)", i + 1);
            _ = if per_level == 10 { writeln!(code, "function f{i}(x) {open} {next} {close} end") } else { writeln!(code, "function f{i}(x) local y = {open}{next}{close} end") };
        }
        sees_past(kind, &format!("{code}RegisterNetEvent('a', function(x) f0(x) end)"));
    }
}
