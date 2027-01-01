//! Compares models on judged public findings. Sends code, so it only runs by hand:
//! `AI_CASES=cases.tsv AI_OUT=<folder> AI_PROVIDER=gemini AI_MODEL=<id> cargo test -p five_security compare -- --ignored --nocapture`
//! One case per line: name, truth (`hole` or `harmless`), folder, resource folder, file, rule, detail, line.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use engine::fix::Scanned;

use super::*;

#[test]
#[ignore]
fn compare() {
    let [cases, out, provider, model] = ["AI_CASES", "AI_OUT", "AI_PROVIDER", "AI_MODEL"].map(|name| std::env::var(name).unwrap());
    let limit = std::env::var("AI_LIMIT").map_or(1.0, |v| v.parse().unwrap());
    let settings = Settings { provider, fast: model.clone(), limit, ..Settings::default() };
    let choice = settings.choice(&providers(Path::new("nowhere")), false).unwrap();
    let folder = PathBuf::from(out).join(model.replace('/', "-"));
    fs::create_dir_all(&folder).unwrap();
    let (mut table, mut fixes, mut sums) = (String::new(), String::new(), BTreeMap::<(String, String), usize>::new());
    let (mut times, before) = (Vec::new(), spend::spent(&folder));
    for case in fs::read_to_string(cases).unwrap().lines() {
        let [name, truth, root, dir, file, rule, detail, line] = case.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let draft = Scanned::new(Path::new(root), Path::new(dir)).and_then(|s| s.draft(file, rule, detail, line.parse().unwrap()));
        let Ok(draft) = draft.inspect_err(|e| println!("{name}: {e}")) else { continue };
        let message = judge::message(&draft, &std::env::var("AI_ANSWER").unwrap_or_default(), judge::Language::English);
        if std::env::var("AI_DRY").is_ok() {
            println!("{name}\t{truth}\t{rule}\t{} bytes, at most {:.4} $", message.len(), spend::expected(&choice, &message).1);
            continue;
        }
        let (start, paid) = (Instant::now(), spend::spent(&folder));
        let result = judge(&folder, &choice, &draft, &message, false);
        let (seconds, cost) = (start.elapsed().as_secs_f64(), spend::spent(&folder) - paid);
        if cost > 0.0 {
            times.push(seconds);
        }
        let (verdict, fix, reason) = match result {
            Ok(w) => {
                if let Some(f) = &w.fixed {
                    let lines: String = f.diff.iter().filter(|(tag, _)| *tag != ' ').map(|(tag, l)| format!("{tag}{l}\n")).collect();
                    _ = write!(fixes, "## {name} {truth} {rule} {}:{line}\n{lines}\n", draft.file);
                }
                let fix = if w.fixed.is_some() { "fix" } else { w.verdict.fix_error.unwrap_or("-") };
                (format!("{:?}", w.verdict.verdict), fix, format!("{} | {} | {}", w.verdict.reason, w.verdict.attack, w.verdict.missing.join(" ")))
            }
            Err(e) if e == "ai.unreadable" => (e, "-", String::new()),
            Err(e) => {
                println!("stopped at {name}: {e}");
                break;
            }
        };
        println!("{name}\t{truth}\t{verdict}\t{fix}\t{seconds:.1} s\t{cost:.5} $");
        _ = writeln!(table, "{name}\t{truth}\t{rule}\t{verdict}\t{fix}\t{seconds:.1}\t{cost:.5}\t{}", reason.replace(['\n', '\t'], " "));
        *sums.entry((truth.into(), verdict)).or_default() += 1;
        *sums.entry((truth.into(), fix.into())).or_default() += 1;
    }
    fs::write(folder.join("table.tsv"), table).unwrap();
    fs::write(folder.join("fixes.txt"), fixes).unwrap();
    times.sort_by(f64::total_cmp);
    println!("{sums:#?}\nmedian {:.1?} s, {:.4} $", times.get(times.len() / 2), spend::spent(&folder) - before);
}
