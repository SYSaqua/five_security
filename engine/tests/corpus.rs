use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use engine::{Finding, UNANALYZABLE, scan};

#[test]
#[ignore = "needs the corpus sources: bash corpus/fetch.sh"]
fn corpus_hits_match_the_checked_snapshots() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("corpus");
    let mut failures = Vec::new();
    let public = fs::read_to_string(corpus.join("sources.txt")).unwrap();
    let private = fs::read_to_string(corpus.join("local/sources.txt")).unwrap_or_default();
    let sources = public.lines().map(|l| (l, "snapshots")).chain(private.lines().map(|l| (l, "local")));
    for (line, snapshots) in sources.filter(|(l, _)| !l.trim().is_empty() && !l.starts_with('#')) {
        let mut parts = line.split('|').map(str::trim);
        let (name, source) = (parts.next().unwrap(), parts.next().unwrap());
        let dir = if source.starts_with("https://") { corpus.join("src").join(name) } else { PathBuf::from(source) };
        if !dir.is_dir() {
            failures.push(format!("{name}: missing at {}", dir.display()));
            continue;
        }
        let report = scan(&dir).unwrap_or_else(|e| panic!("{name}: {e}"));
        let hits: Vec<String> = report.findings.iter().filter(|f| f.rule != UNANALYZABLE || f.detail == "scan.panicked").map(hit).collect();

        let snapshot = corpus.join(snapshots).join(format!("{name}.txt"));
        let _ = fs::remove_file(snapshot.with_extension("new"));
        let verdicts: BTreeMap<String, String> = fs::read_to_string(&snapshot)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once(" # ").map(|(h, v)| (h.to_string(), v.to_string())))
            .collect();
        let mut current: Vec<String> = hits.iter().map(|h| format!("{h} # {}", verdicts.get(h).map_or("?", String::as_str))).collect();
        current.sort();
        current.dedup();
        let unchecked = current.iter().filter(|l| l.ends_with(" # ?")).count();
        let changed = current.len() != verdicts.len() || hits.iter().any(|h| !verdicts.contains_key(h));
        if changed || unchecked > 0 {
            fs::write(snapshot.with_extension("new"), current.join("\n") + "\n").unwrap();
            failures.push(format!("{name}: {} hits, {unchecked} unchecked, snapshot {}", current.len(), if changed { "changed" } else { "same" }));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
#[ignore = "needs the corpus sources: bash corpus/fetch.sh"]
fn fixes_are_told_from_holes() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("corpus");
    let pairs = fs::read_to_string(corpus.join("pairs.txt")).unwrap();
    let mut failures = Vec::new();
    for line in pairs.lines().filter(|l| !l.trim().is_empty() && !l.starts_with('#')) {
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let (name, commit, keys) = (parts[0], &parts[2][..7], parts[3]);
        let dir = corpus.join("src/pairs").join(format!("{name}-{commit}"));
        let count = |state: &str, key: &str| {
            let report = scan(&dir.join(state)).unwrap_or_else(|e| panic!("{name} {state}: {e}"));
            report.findings.iter().filter(|f| f.detail == key).count()
        };
        for key in keys.split_whitespace().filter(|k| *k != "-") {
            let (before, after) = (count("before", key), count("after", key));
            if before <= after {
                failures.push(format!("{name} {commit}: {key} {before} times before the fix, {after} after"));
            }
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

fn hit(f: &Finding) -> String {
    let place = if f.resource.is_empty() { f.file.clone() } else { format!("{}/{}", f.resource, f.file) };
    format!("{:?} {} {place}:{} {}{}", f.severity, f.rule, f.line, f.detail, if f.certain { "" } else { " ~" })
}
