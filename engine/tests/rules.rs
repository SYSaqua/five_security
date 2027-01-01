use std::path::Path;

use engine::{Report, Severity, scan};

fn fixture(name: &str) -> Report {
    scan(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures").join(name)).unwrap()
}

fn hits<'a>(report: &'a Report, rule: &str) -> Vec<(Severity, &'a str, &'a str, usize, &'a str)> {
    report
        .findings
        .iter()
        .filter(|f| f.rule == rule)
        .map(|f| (f.severity, f.resource.as_str(), f.file.as_str(), f.line, f.detail.as_str()))
        .collect()
}

type Line<'a> = (Severity, &'a str, usize, &'a str);

fn lines<'a>(report: &'a Report, rule: &str) -> Vec<Line<'a>> {
    level(report, rule, true)
}

fn doubts<'a>(report: &'a Report, rule: &str) -> Vec<Line<'a>> {
    level(report, rule, false)
}

fn level<'a>(report: &'a Report, rule: &str, certain: bool) -> Vec<Line<'a>> {
    let found = report.findings.iter().filter(|f| f.rule == rule && f.certain == certain);
    let mut list: Vec<_> = found.map(|f| (f.severity, f.file.as_str(), f.line, f.detail.as_str())).collect();
    list.sort_by(|a, b| (a.1, a.2).cmp(&(b.1, b.2)));
    list
}

#[test]
fn sec01_hits_the_fixture() {
    use Severity::*;
    let (f, report) = ("server.lua", fixture("sec01/bad"));
    let of = |resource: &str, certain: bool| -> Vec<_> {
        let found = report.findings.iter().filter(|f| f.rule == "SEC-01" && f.resource == resource && f.certain == certain);
        let mut list: Vec<_> = found.map(|f| (f.severity, f.file.as_str(), f.line, f.detail.as_str())).collect();
        list.sort_by_key(|l| (l.1, l.2));
        list
    };
    assert_eq!(
        of("shop", true),
        [
            (Critical, f, 4, "sec01.amount"),
            (High, f, 11, "sec01.amount"),
            (High, f, 15, "sec01.amount"),
            (High, f, 20, "sec01.target"),
            (High, f, 27, "sec01.target"),
            (Critical, f, 31, "sec01.command"),
            (High, f, 35, "sec01.value"),
            (Critical, f, 39, "sec01.amount"),
            (Low, f, 57, "sec01.account"),
        ]
    );
    assert_eq!(of("shop", false), [(Medium, f, 43, "sec01.status"), (Medium, f, 50, "sec01.stored"), (Medium, f, 62, "sec01.setter"), (Medium, f, 66, "sec01.spawn")]);
    assert_eq!(
        of("market", true),
        [
            (Critical, "helpers.lua", 10, "sec01.price"),
            (Critical, f, 7, "sec01.amount"),
            (Critical, f, 23, "sec01.amount"),
            (High, f, 29, "sec01.item"),
            (Critical, f, 38, "sec01.amount"),
            (Critical, f, 44, "sec01.amount"),
            (High, f, 53, "sec01.vehicle"),
            (High, f, 58, "sec01.event"),
            (Critical, f, 78, "sec01.amount"),
            (High, f, 83, "sec01.value"),
            (High, f, 86, "sec01.item"),
            (High, f, 90, "sec01.amount"),
            (High, f, 91, "sec01.value"),
            (Critical, f, 97, "sec01.amount"),
            (Critical, f, 102, "sec01.amount"),
            (High, f, 110, "sec01.value"),
            (Critical, f, 116, "sec01.amount"),
            (Critical, f, 120, "sec01.amount"),
            (Critical, f, 125, "sec01.amount"),
            (High, f, 131, "sec01.item"),
            (Critical, f, 136, "sec01.amount"),
            (Critical, f, 147, "sec01.amount"),
        ]
    );
    assert_eq!(of("market", false), [(Medium, f, 64, "sec01.negative"), (High, f, 68, "sec01.amount"), (Medium, f, 71, "sec01.stored")]);
    let price = report.findings.iter().find(|f| f.detail == "sec01.price").unwrap();
    assert_eq!(price.entry.as_ref().map(|e| (e.file.as_str(), e.line)), Some((f, 12)));
}

#[test]
fn sec01_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec01/good"), "SEC-01"), []);
}

#[test]
fn sec02_hits_the_fixture() {
    use Severity::*;
    let (f, report) = ("server.lua", fixture("sec02/bad"));
    assert_eq!(
        lines(&report, "SEC-02"),
        [
            (High, f, 4, "sec02.event"),
            (High, f, 8, "sec02.event"),
            (High, f, 12, "sec02.command"),
            (High, f, 16, "sec02.command"),
            (High, f, 20, "sec02.event"),
            (High, f, 25, "sec02.client_position"),
            (High, f, 42, "sec02.never"),
            (High, f, 50, "sec02.any_job"),
            (High, f, 54, "sec02.event"),
            (High, f, 64, "sec02.event"),
            (High, f, 68, "sec02.event"),
        ]
    );
    assert_eq!(doubts(&report, "SEC-02"), [
        (Medium, "client.lua", 3, "sec02.client_command"),
        (Medium, "client.lua", 6, "sec02.client_command"),
        (Medium, f, 31, "sec02.global_state"),
        (High, f, 37, "sec02.event"),
    ]);
}

#[test]
fn sec02_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec02/good"), "SEC-02"), []);
}

#[test]
fn sec03_hits_the_fixture() {
    use Severity::*;
    let (f, report) = ("server.lua", fixture("sec03/bad"));
    assert_eq!(lines(&report, "SEC-03"), [(High, f, 3, "sec03.client"), (High, f, 8, "sec03.client"), (High, f, 22, "sec03.client")]);
    assert_eq!(doubts(&report, "SEC-03"), [(Low, f, 12, "sec03.concat"), (Medium, f, 17, "sec03.type"), (Low, f, 32, "sec03.concat")]);
}

#[test]
fn sec03_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec03/good"), "SEC-03"), []);
}

#[test]
fn sec04_hits_the_fixture() {
    use Severity::*;
    let (lua, js) = ("server.lua", "server.js");
    let report = fixture("sec04/bad");
    assert_eq!(
        lines(&report, "SEC-04"),
        [
            (High, "broken.lua", 1, "sec04.remote_code_unparsed"),
            (Critical, lua, 3, "sec04.remote_code"),
            (Critical, lua, 7, "sec04.remote_code"),
            (Critical, lua, 11, "sec04.obfuscated_code"),
            (Critical, lua, 21, "sec04.remote_code"),
            (Critical, lua, 29, "sec04.remote_code"),
            (Critical, lua, 30, "sec04.remote_code"),
            (Critical, lua, 34, "sec04.writes_file"),
            (Critical, lua, 45, "sec04.remote_code"),
            (Critical, lua, 48, "sec04.remote_code"),
            (Critical, "steals.js", 3, "sec04.js_remote_code"),
            (Critical, "steals.js", 4, "sec04.sends_key"),
            (Critical, "steals.js", 6, "sec04.js_remote_code"),
            (Critical, "steals.lua", 2, "sec04.sends_key"),
            (High, "steals.lua", 5, "sec04.writes_other"),
            (Critical, "steals.lua", 8, "sec04.opens_commands"),
            (Critical, "steals.lua", 11, "sec04.packed_code"),
            (High, "steals.lua", 12, "sec04.hidden_call"),
            (Critical, "steals.lua", 13, "sec04.packed_code"),
        ]
    );
    assert_eq!(
        doubts(&report, "SEC-04"),
        [
            (Medium, js, 2, "sec04.child_process"),
            (Medium, js, 3, "sec04.js_eval"),
            (Medium, js, 7, "sec04.js_near"),
            (Medium, lua, 2, "sec04.phones_home"),
            (Medium, lua, 10, "sec04.shell"),
            (Medium, lua, 12, "sec04.url"),
            (Low, lua, 13, "sec04.blob"),
            (Low, lua, 14, "sec04.dynamic_code"),
            (High, lua, 36, "sec04.reads_key"),
            (High, "steals.js", 5, "sec04.writes_other"),
            (High, "steals.lua", 3, "sec04.sends_key"),
            (Medium, "steals.lua", 4, "sec04.sends_players"),
            (High, "steals.lua", 6, "sec04.writes_other"),
            (High, "steals.lua", 7, "sec04.fixed_admin"),
            (Medium, "steals.lua", 9, "sec04.fixed_person"),
            (Low, "steals.lua", 14, "sec04.dynamic_code"),
            (Medium, "steals.lua", 15, "sec04.obfuscated"),
            (Medium, "webpack.config.js", 1, "sec04.child_process"),
        ]
    );
    assert!(hits(&report, engine::UNANALYZABLE).iter().any(|h| h.2 == "broken.lua"));
}

#[test]
fn sec04_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec04/good"), "SEC-04"), []);
}

#[test]
fn sec04_finds_what_hides_a_backdoor() {
    use Severity::*;
    let report = fixture("sec04_hidden/bad");
    assert_eq!(
        lines(&report, "SEC-04"),
        [
            (Critical, "cache/worker.js", 5, "sec04.js_loader"),
            (Critical, "client.lua", 2, "sec04.hidden_call"),
            (Critical, "fonts/code.ttf", 0, "sec04.media_code"),
            (High, "fxmanifest.lua", 5, "sec04.offscreen"),
            (High, "fxmanifest.lua", 6, "sec04.disguised_script"),
            (High, "fxmanifest.lua", 7, "sec04.hidden_script"),
            (High, "fxmanifest.lua", 8, "sec04.stock_name"),
            (Critical, "html/app.js", 1, "sec04.js_remote_code"),
            (Critical, "lib/notes.txt", 1, "sec04.known"),
            (Critical, "lib/unlisted.js", 2, "sec04.js_remote_code"),
            (High, "server.lua", 1, "sec04.offscreen"),
            (High, "server.lua", 2, "sec04.file_loader"),
        ]
    );
    assert_eq!(
        doubts(&report, "SEC-04"),
        [
            (Medium, "fonts/icons.woff2", 0, "sec04.media_text"),
            (Medium, "fonts/tail.ttf", 0, "sec04.media_trailing"),
            (Medium, "fxmanifest.lua", 2, "sec04.remote_ui"),
            (Medium, "html/icon.svg", 1, "sec04.svg_script"),
            (Medium, "html/index.html", 3, "sec04.remote_script"),
            (Low, "html/index.html", 4, "sec04.unpinned_script"),
        ]
    );
}

#[test]
fn sec04_stays_quiet_on_ordinary_fonts_and_bundles() {
    assert_eq!(hits(&fixture("sec04_hidden/good"), "SEC-04"), []);
}

#[test]
fn sec05_hits_the_fixture() {
    use Severity::*;
    let report = fixture("sec05/bad");
    assert_eq!(
        lines(&report, "SEC-05"),
        [(Medium, "server.cfg", 0, "sec05.state_bags"), (Medium, "server.cfg", 1, "sec05.entity_lockdown"), (High, "server.lua", 10, "sec05.identity")]
    );
    assert_eq!(doubts(&report, "SEC-05"), [(Low, "server.lua", 2, "sec05.trusted"), (Low, "server.lua", 17, "sec05.client_state")]);
}

#[test]
fn sec05_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec05/good"), "SEC-05"), []);
}

#[test]
fn sec06_hits_the_fixture_and_its_exec_files() {
    use Severity::*;
    let report = fixture("sec06/bad");
    assert_eq!(
        hits(&report, "SEC-06"),
        [
            (Critical, "", "server.cfg", 3, "sec06.secret_public"),
            (Critical, "settings", "secrets.cfg", 1, "sec06.secret_public"),
            (Critical, "", "server.cfg", 4, "sec06.secret_public"),
            (Critical, "", "server.cfg", 14, "sec06.secret_public"),
            (High, "", "server.cfg", 15, "sec06.sv_lan"),
            (High, "", "server.cfg", 5, "sec06.rcon_weak"),
            (Medium, "", "cfg/db.cfg", 1, "sec06.db_root"),
            (High, "", "server.cfg", 6, "sec06.script_hook"),
            (Medium, "", "server.cfg", 7, "sec06.phone_explosions"),
            (High, "", "server.cfg", 16, "sec06.dev_mode"),
            (Info, "", "server.cfg", 0, "sec06.networked_sounds"),
            (Critical, "", "server.cfg", 19, "sec06.everyone"),
            (Medium, "", "server.cfg", 17, "sec06.sandbox"),
            (Low, "", "server.cfg", 18, "sec06.sandbox"),
            (Low, "", "server.cfg", 8, "sec06.request_control"),
            (Info, "", "server.cfg", 0, "sec06.perf_open"),
            (Info, "", "server.cfg", 0, "sec06.endpoint_privacy"),
        ]
    );
    let unanalyzable: Vec<_> = hits(&report, engine::UNANALYZABLE).iter().map(|h| (h.1, h.2)).collect();
    let share = "//127.0.0.1/none/net.cfg";
    assert_eq!(unanalyzable, [("paid", "settings.cfg"), ("", "missing.cfg"), ("", share), ("settings", share)]);
    assert_eq!(report.findings.iter().filter(|f| f.file == share && f.detail == "cfg.network").count(), 2);
    assert!(report.findings.iter().any(|f| f.resource == "paid" && f.detail == "cfg.escrow"));
}

#[test]
fn sec06_reports_oxmysql_without_a_connection_string() {
    let report = fixture("sec06/oxmysql");
    assert!(hits(&report, "SEC-06").contains(&(Severity::Info, "", "server.cfg", 0, "sec06.db_no_connection")));
}

#[test]
fn sec06_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec06/good"), "SEC-06"), []);
}

#[test]
fn sec07_hits_the_fixture() {
    use Severity::*;
    let report = fixture("sec07/bad");
    assert_eq!(lines(&report, "SEC-07"), [(High, "client.lua", 7, "sec07.load")]);
    assert_eq!(
        doubts(&report, "SEC-07"),
        [
            (Medium, "client.lua", 2, "sec07.relay"),
            (Medium, "client.lua", 12, "sec07.command"),
            (Medium, "html/app.js", 4, "sec07.html"),
            (Medium, "html/app.js", 11, "sec07.html"),
            (High, "html/app.js", 13, "sec07.eval"),
            (Low, "html/bundle.js", 1, "sec07.raw"),
            (Low, "html/index.html", 4, "sec07.raw"),
            (Medium, "html/index.html", 9, "sec07.html"),
        ]
    );
    let entry = report.findings.iter().find(|f| f.file == "html/app.js" && f.line == 4).and_then(|f| f.entry.as_ref());
    assert_eq!(entry.map(|e| e.line), Some(7));
}

#[test]
fn sec07_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec07/good"), "SEC-07"), []);
}

#[test]
fn sec08_hits_the_fixture() {
    use Severity::*;
    assert_eq!(
        hits(&fixture("sec08/bad"), "SEC-08"),
        [(High, "kick", "server.lua", 1, "sec08.no_auth"), (High, "res", "server.lua", 2, "sec08.no_auth"), (Medium, "status", "server.lua", 1, "sec08.no_auth")]
    );
}

#[test]
fn sec08_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec08/good"), "SEC-08"), []);
}

#[test]
fn sec09_hits_the_fixture() {
    use Severity::*;
    let (f, report) = ("server.lua", fixture("sec09/bad"));
    assert_eq!(lines(&report, "SEC-09"), [(Medium, f, 7, "sec09.dimension")]);
    assert_eq!(doubts(&report, "SEC-09"), [(High, f, 3, "sec09.reward"), (Medium, f, 11, "sec09.revive"), (Low, f, 15, "sec09.flood"), (Medium, f, 19, "sec09.request"), (Low, f, 24, "sec09.only_pays"), (Medium, f, 29, "sec09.setup"), (Medium, f, 33, "sec09.garage"), (Low, f, 41, "sec09.flood"), (Low, f, 49, "sec09.flood"), (Medium, f, 56, "sec09.revive"), (Medium, f, 63, "sec09.reward"), (Low, f, 68, "sec09.far"), (Medium, f, 73, "sec09.item")]);
}

#[test]
fn sec09_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec09/good"), "SEC-09"), []);
}

#[test]
fn sec10_hits_the_fixture() {
    use Severity::*;
    let report = fixture("sec10/bad");
    assert_eq!(
        lines(&report, "SEC-10"),
        [(High, "html/app.js", 1, "sec10.token"), (High, "shared/config.lua", 3, "sec10.webhook"), (High, "shared/config.lua", 4, "sec10.database")]
    );
    assert_eq!(doubts(&report, "SEC-10"), [(Low, "server/main.lua", 2, "sec10.server"), (Medium, "shared/config.lua", 5, "sec10.named"), (Low, "tools/bot.js", 2, "sec10.server")]);
}

#[test]
fn sec10_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec10/good"), "SEC-10"), []);
}

#[test]
fn sec12_hits_the_fixture() {
    use Severity::*;
    let (f, report) = ("server.lua", fixture("sec12/bad"));
    assert_eq!(lines(&report, "SEC-12"), [(Medium, f, 3, "sec12.entity"), (Medium, f, 7, "sec12.record"), (High, f, 15, "sec12.player"), (Medium, f, 19, "sec12.move"), (Medium, f, 24, "sec12.forged_source"), (Medium, f, 28, "sec12.internal_event"), (Medium, f, 29, "sec12.record"), (Medium, f, 78, "sec12.record")]);
    assert_eq!(doubts(&report, "SEC-12"), [(Medium, f, 11, "sec12.insert"), (Low, f, 38, "sec12.leak"), (Low, f, 42, "sec12.relay"), (High, f, 47, "sec12.shared"), (Medium, f, 55, "sec12.lock"), (Medium, f, 59, "sec12.store"), (Medium, f, 67, "sec12.any_employee"), (Medium, f, 74, "sec12.consent")]);
}

#[test]
fn sec12_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec12/good"), "SEC-12"), []);
}

#[test]
fn sec13_hits_the_fixture() {
    use Severity::*;
    let (f, report) = ("server.lua", fixture("sec13/bad"));
    assert_eq!(lines(&report, "SEC-13"), [(High, f, 7, "sec13.redeem"), (High, f, 14, "sec13.stale_funds"), (Low, f, 20, "sec13.source"), (High, f, 27, "sec13.unpaid"), (High, f, 65, "sec13.redeem"), (High, f, 73, "sec13.unpaid"), (High, f, 82, "sec13.redeem")]);
    assert_eq!(doubts(&report, "SEC-13"), [(High, f, 41, "sec13.late_lock"), (Medium, f, 48, "sec13.claim"), (Low, f, 55, "sec13.no_player"), (Low, f, 90, "sec13.twice"), (Low, f, 97, "sec13.twice")]);
}

#[test]
fn sec13_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("sec13/good"), "SEC-13"), []);
}

#[test]
fn a_second_scan_says_the_same() {
    let print = || format!("{:?}", fixture("sec01/bad").findings);
    let first = print();
    assert!((0..5).all(|_| print() == first));
}

#[test]
fn every_finding_has_a_text_and_a_test() {
    let texts = include_str!("../../app/src/locale/de.json");
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/rules");
    let sources: Vec<String> = std::fs::read_dir(rules).unwrap().map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap()).collect();
    let halves = || sources.iter().map(|s| s.split_once("#[cfg(test)]").unwrap_or((s, "")));
    let tests: String = halves().map(|h| h.1).chain([include_str!("rules.rs"), include_str!("scan.rs"), include_str!("hostile.rs")]).collect();
    for (source, _) in halves() {
        for part in source.split('"').filter(|p| p.starts_with("sec") || p.starts_with("perf") || p.starts_with("flow.")) {
            let Some((rule, name)) = part.split_once('.') else { continue };
            if rule.len() <= 6 && !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                assert!(texts.contains(&format!("\"{part}\":")), "no text for {part}");
                assert!(tests.contains(&format!("\"{part}\"")), "no test for {part}");
            }
        }
    }
}

#[test]
fn every_rule_has_a_profile_whose_examples_hold() {
    let texts = include_str!("../../app/src/locale/de.json");
    let profiles: serde_json::Map<String, serde_json::Value> = serde_json::from_str(include_str!("../../knowledge/rules.json")).unwrap();
    let root = std::env::temp_dir().join(format!("five_security-profiles-{}", std::process::id()));
    let hits = |rule: &str, file: &str, code: &str| {
        let res = root.join("resources/res");
        std::fs::create_dir_all(&res).unwrap();
        let page = if file.ends_with(".js") { "ui_page" } else { file.strip_suffix(".lua").unwrap_or("files") };
        let key = if matches!(page, "server" | "client") { format!("{page}_script") } else { page.to_string() };
        std::fs::write(res.join("fxmanifest.lua"), format!("{key} '{file}'\nuse_experimental_fxv2_oal 'yes'\n")).unwrap();
        std::fs::write(root.join("server.cfg"), "").unwrap();
        std::fs::write(if file == "server.cfg" { root.join(file) } else { res.join(file) }, code).unwrap();
        let found = scan(&root).unwrap().findings.iter().filter(|f| f.rule == rule).count();
        std::fs::remove_dir_all(&root).unwrap();
        found
    };
    for dir in std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures")).unwrap() {
        let name = dir.unwrap().file_name().to_string_lossy().to_uppercase();
        if name.ends_with(|c: char| c.is_ascii_digit()) {
            let rule = format!("{}-{}", &name[..name.len() - 2], &name[name.len() - 2..]);
            assert!(profiles.contains_key(&rule) && texts.contains(&format!("\"known.{rule}\":")), "no profile for {rule}");
        }
    }
    for (rule, p) in &profiles {
        assert!(p["version"].as_u64() > Some(0) && p["links"].as_array().is_some_and(|l| !l.is_empty()), "{rule}");
        // PERF-06 reads the header of a binary file.
        let Some(file) = p["file"].as_str().or_else(|| { assert_eq!(rule, "PERF-06"); None }) else { continue };
        // An empty `server.cfg` already has findings.
        let [none, bad, good] = ["", p["bad"].as_str().unwrap(), p["good"].as_str().unwrap()].map(|code| hits(rule, file, code));
        assert!(bad > none && good <= none, "{rule}: {bad} in the unsafe example, {good} in the safe one, {none} without");
    }
}

/// A safe case is a block of code, a line of `server.cfg` or a streamed file.
#[test]
fn every_rule_has_three_unsafe_and_three_safe_cases() {
    fn cases(dir: &Path) -> usize {
        let count = |path: std::path::PathBuf| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let text = || std::fs::read_to_string(&path).unwrap().replace('\r', "");
            match name.rsplit('.').next().unwrap() {
                _ if path.is_dir() => cases(&path),
                _ if name == "fxmanifest.lua" => 0,
                "cfg" => text().lines().filter(|l| !l.is_empty() && !l.starts_with('#')).count(),
                "lua" | "js" | "html" | "vue" => text().split("\n\n").filter(|b| !b.trim().is_empty()).count(),
                _ => 1,
            }
        };
        std::fs::read_dir(dir).unwrap().map(|e| count(e.unwrap().path())).sum()
    }
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../fixtures");
    for dir in std::fs::read_dir(&fixtures).unwrap().map(|d| d.unwrap().path()).filter(|d| d.join("bad").is_dir()) {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let rule = name.split('_').next().unwrap().to_uppercase();
        let rule = format!("{}-{}", &rule[..rule.len() - 2], &rule[rule.len() - 2..]);
        let bad = scan(&dir.join("bad")).unwrap().findings.iter().filter(|f| f.rule == rule).count();
        assert!(bad >= 3 && cases(&dir.join("good")) >= 3, "{name}: {bad} unsafe, {} safe", cases(&dir.join("good")));
    }
}

#[test]
fn perf01_hits_the_fixture() {
    use Severity::*;
    let busy = |file, line| (High, file, line, "perf01.busy");
    let polls = (Low, "server.lua", 10, "perf01.result");
    assert_eq!(lines(&fixture("perf01/bad"), "PERF-01"), [busy("client.lua", 3), busy("client.lua", 7), busy("client.lua", 11), busy("server.lua", 1), polls]);
}

#[test]
fn perf01_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("perf01/good"), "PERF-01"), []);
}

#[test]
fn perf02_hits_the_fixture() {
    use Severity::*;
    let c = "client.lua";
    assert_eq!(
        lines(&fixture("perf02/bad"), "PERF-02"),
        [(Low, c, 2, "perf02.idle"), (Info, c, 12, "perf02.gated"), (Low, c, 24, "perf02.idle"), (Low, "server.lua", 2, "perf02.server")]
    );
}

#[test]
fn perf02_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("perf02/good"), "PERF-02"), []);
}

#[test]
fn perf03_hits_the_fixture() {
    use Severity::*;
    let c = "client.lua";
    assert_eq!(
        lines(&fixture("perf03/bad"), "PERF-03"),
        [
            (High, c, 5, "perf03.server_event"),
            (Medium, c, 6, "perf03.state"),
            (Low, c, 7, "perf03.export"),
            (Low, c, 8, "perf03.pool"),
            (Info, c, 9, "perf03.nui"),
            (Low, c, 21, "perf03.pool"),
            (Low, c, 27, "perf03.event"),
            (Low, "server.lua", 4, "perf03.pool"),
        ]
    );
}

#[test]
fn perf03_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("perf03/good"), "PERF-03"), []);
}

#[test]
fn perf04_hits_the_fixture() {
    use Severity::*;
    let s = "server.lua";
    let each = |line| (Low, s, line, "perf04.loop");
    assert_eq!(lines(&fixture("perf04/bad"), "PERF-04"), [each(4), (Medium, s, 11, "perf04.tick"), each(29), each(31)]);
}

#[test]
fn perf04_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("perf04/good"), "PERF-04"), []);
}

#[test]
fn perf05_hits_the_fixture() {
    use Severity::*;
    let c = "client.lua";
    assert_eq!(
        lines(&fixture("perf05/bad"), "PERF-05"),
        [(Info, c, 4, "perf05.player_ped"), (Info, c, 5, "perf05.distance"), (Info, c, 6, "perf05.hash")]
    );
}

#[test]
fn perf05_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("perf05/good"), "PERF-05"), []);
}

#[test]
fn perf06_hits_the_fixture() {
    use Severity::*;
    assert_eq!(
        lines(&fixture("perf06/bad"), "PERF-06"),
        [(Low, "stream/big.ytd", 0, "perf06.large"), (Medium, "stream/huge.ydr", 0, "perf06.oversized"), (Low, "stream/old.ytd", 0, "perf06.large")]
    );
}

#[test]
fn perf06_stays_quiet_on_the_counterexample() {
    let report = fixture("perf06/good");
    assert_eq!(hits(&report, "PERF-06"), []);
    let locked = report.resources.iter().find(|r| r.name == "locked").unwrap();
    assert!(locked.files.iter().any(|f| f.path == "stream/car.yft" && f.encrypted));
}

#[test]
fn perf07_hits_the_fixture() {
    use Severity::*;
    let (s, report) = ("server.lua", fixture("perf07/bad"));
    assert_eq!(
        lines(&report, "PERF-07"),
        [(Low, s, 11, "perf07.players"), (Low, s, 18, "perf07.players"), (Low, s, 19, "perf07.broadcast"), (Low, s, 20, "perf07.broadcast")]
    );
    assert_eq!(
        doubts(&report, "PERF-07"),
        [(Low, "calls.lua", 6, "perf07.whole_list"), (Info, s, 9, "perf07.grows"), (Low, s, 28, "perf07.whole_list"), (Info, s, 33, "perf07.grows")]
    );
}

#[test]
fn perf07_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("perf07/good"), "PERF-07"), []);
}

#[test]
fn perf08_hits_the_fixture() {
    use Severity::Medium;
    let (c, s) = ("client.lua", "server.lua");
    assert_eq!(
        lines(&fixture("perf08/bad"), "PERF-08"),
        [(Medium, c, 4, "perf08.vector"), (Medium, c, 8, "perf08.vector"), (Medium, c, 14, "perf08.vector"), (Medium, c, 17, "perf08.type"), (Medium, s, 2, "perf08.vector")]
    );
}

#[test]
fn perf08_stays_quiet_on_the_counterexample() {
    assert_eq!(hits(&fixture("perf08/good"), "PERF-08"), []);
}

#[test]
fn findings_carry_their_snippet() {
    let report = fixture("sec01/bad");
    let f = report.findings.iter().find(|f| f.rule == "SEC-01" && f.line == 4).unwrap();
    assert_eq!(f.start, 2);
    assert_eq!(f.snippet.lines().nth(2), Some("    xPlayer.addMoney(amount)"));
    assert!(report.findings.iter().filter(|f| !f.resource.is_empty()).all(|f| f.dir.join(&f.file).is_file()));
}
