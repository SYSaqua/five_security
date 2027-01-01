use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;

use engine::{Finding, Severity, scan};

const NEAR: usize = 3;

const ACCESS: &[&str] = &["SEC-01", "SEC-02", "SEC-05", "SEC-09", "SEC-12", "SEC-13"];

fn rules(class: &str) -> &'static [&'static str] {
    match class {
        "client-value" => &["SEC-01", "SEC-02", "SEC-09", "SEC-12"],
        "permission" => &["SEC-01", "SEC-02", "SEC-09", "SEC-12"],
        "no-limit" => &["SEC-01", "SEC-09"],
        "ownership" => &["SEC-01", "SEC-12"],
        "flow" => &["SEC-13"],
        "state" => &["SEC-05", "SEC-12"],
        "sql" => &["SEC-03"],
        "backdoor" => &["SEC-04"],
        "nui" => &["SEC-07"],
        "http" => &["SEC-08"],
        "secret" => &["SEC-10"],
        "perf" => &["PERF-01", "PERF-02", "PERF-03", "PERF-04", "PERF-05", "PERF-07"],
        _ => &[],
    }
}

/// NEAR: the event or the place has a hole, but not one this rule looks for there.
const VERDICTS: [&str; 4] = ["RIGHT", "NEAR", "WRONG", "UNREAD"];

struct Row {
    class: String,
    certain: bool,
    file: String,
    line: usize,
    entry: String,
    text: String,
}

fn rows(path: &Path) -> Vec<Vec<String>> {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().skip(1).filter(|l| !l.trim().is_empty()).map(|l| l.split('\t').map(str::to_string).collect()).collect()
}

fn entry(f: &Finding) -> String {
    f.entry.as_ref().map(|e| format!("{}:{}", e.file, e.line)).unwrap_or_default()
}

#[test]
#[ignore = "needs the private lists in corpus/local"]
fn finds_what_people_found() {
    let local = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("corpus/local");
    let group = std::env::var("TRUTH").unwrap_or_else(|_| "dev".into());
    let mut out = String::new();
    let mut classes: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    let mut judged: BTreeMap<(bool, Severity), [usize; 4]> = BTreeMap::new();
    let mut logic = 0;
    for bench in fs::read_dir(&local).unwrap().flatten().map(|b| b.path()).filter(|b| b.join("truth").join(&group).is_dir()) {
        let report = scan(&bench.join("src").join(&group)).unwrap();
        let lists: Vec<_> = fs::read_dir(bench.join("truth").join(&group)).unwrap().flatten().map(|e| e.path()).collect();
        let lists_of = |resource: &str, kind: &str| {
            let mut all = Vec::new();
            for p in &lists {
                let name = p.file_name().unwrap().to_string_lossy();
                let is = [".ok.tsv", ".seen.tsv", ".read.tsv"].into_iter().find(|k| name.ends_with(k)).unwrap_or_default();
                if name.split('.').next() == Some(resource) && is == kind {
                    all.extend(rows(p));
                }
            }
            all
        };
        for r in &report.resources {
            let found: Vec<&Finding> = report.findings.iter().filter(|f| f.resource == r.name && f.rule.contains('-')).collect();
            let truth: Vec<Row> = lists_of(&r.name, "")
                .into_iter()
                .filter(|c| c.len() >= 6)
                .map(|c| Row {
                    class: c[0].clone(),
                    certain: c[1] == "certain",
                    file: c[3].clone(),
                    line: c[4].parse().unwrap_or(0),
                    entry: c[5].clone(),
                    text: c.get(6).map(|t| t.chars().take(150).collect()).unwrap_or_default(),
                })
                .collect();
            let places = |kind: &str| -> Vec<(String, usize)> {
                lists_of(&r.name, kind).into_iter().filter(|c| c.len() >= 2).map(|c| (c[0].clone(), c[1].parse().unwrap_or(0))).collect()
            };
            let (fine, seen) = (places(".ok.tsv"), places(".seen.tsv"));
            // One finding read at the code: verdict, rule, file, line, entry, why.
            let read = lists_of(&r.name, ".read.tsv");
            logic += truth.iter().filter(|t| t.class == "logic").count();
            let near = |a: usize, b: usize| a.abs_diff(b) <= NEAR;
            for t in truth.iter().filter(|t| !rules(&t.class).is_empty()) {
                let hits: Vec<_> = found
                    .iter()
                    .filter(|f| {
                        let (same, here) = (rules(&t.class).contains(&f.rule), f.file == t.file && near(f.line, t.line));
                        (here && (same || (ACCESS.contains(&f.rule) && ACCESS.contains(&rules(&t.class)[0])))) || (same && entry(f) == t.entry)
                    })
                    .collect();
                let count = classes.entry(t.class.clone()).or_default();
                count[0] += 1;
                count[1] += usize::from(!hits.is_empty());
                count[2] += usize::from(hits.iter().any(|f| f.file == t.file && near(f.line, t.line)));
                count[3] += usize::from(hits.iter().any(|f| f.certain));
                if hits.is_empty() {
                    writeln!(out, "MISSED {} {} {}/{}:{} <- {} {}", t.class, if t.certain { "certain" } else { "suspected" }, r.name, t.file, t.line, t.entry, t.text).unwrap();
                }
            }
            for f in found.iter().filter(|f| f.rule.starts_with("SEC")) {
                let here = |file: &str, line: usize| f.file == file && near(f.line, line);
                let fits = |t: &Row| rules(&t.class).contains(&f.rule);
                let place = [f.rule as &str, &f.file, &f.line.to_string(), &entry(f)].map(str::to_string);
                let verdict = if let Some(c) = read.iter().find(|c| c.len() >= 5 && c[1..5] == place) {
                    VERDICTS.iter().position(|v| *v == c[0]).expect("verdict")
                } else if truth.iter().any(|t| here(&t.file, t.line) && fits(t)) || seen.iter().any(|(file, line)| *file == f.file && f.line == *line) {
                    0
                } else if fine.iter().any(|(file, line)| here(file, *line)) {
                    2
                } else if truth.iter().any(|t| !matches!(t.class.as_str(), "perf" | "bug") && (here(&t.file, t.line) || entry(f) == t.entry)) {
                    1
                } else {
                    3
                };
                judged.entry((f.certain, f.severity)).or_default()[verdict] += 1;
                if verdict > 0 {
                    let level = if f.certain { "certain" } else { "suspected" };
                    writeln!(out, "{} {level} {} {:?} {} {}/{}:{} <- {}", VERDICTS[verdict], f.rule, f.severity, f.detail, r.name, f.file, f.line, entry(f)).unwrap();
                }
            }
        }
        writeln!(out, "{} suspected findings", report.findings.iter().filter(|f| !f.certain).count()).unwrap();
        fs::write(bench.join(format!("result-{group}.txt")), &out).unwrap();
    }
    let mut total = [0; 4];
    for (class, c) in &classes {
        println!("{class:14} {:4} rows, {:4} found, {:4} at the place, {:4} as certain", c[0], c[1], c[2], c[3]);
        if class != "perf" {
            (0..4).for_each(|i| total[i] += c[i]);
        }
    }
    println!("security: {} of {} holes found ({} %), {} at the place, {} as certain", total[1], total[0], 100 * total[1] / total[0].max(1), total[2], total[3]);
    println!("with {logic} holes in the game logic, which no rule looks for: {} of {} ({} %)", total[1], total[0] + logic, 100 * total[1] / (total[0] + logic).max(1));
    for ((certain, severity), n) in judged.iter().rev() {
        let level = if *certain { "certain" } else { "suspected" };
        println!("{level:9} {severity:?}: {} right, {} only near another hole, {} wrong, {} nobody judged yet", n[0], n[1], n[2], n[3]);
    }
}
