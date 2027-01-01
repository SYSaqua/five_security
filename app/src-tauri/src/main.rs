#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use ai::judge::{self, Verdict, Weighed};
use ai::spend;
use engine::fix::{Draft, Scanned};
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

/// Async: the blocking dialog would deadlock on the main thread.
#[tauri::command]
async fn pick_folder(window: tauri::WebviewWindow) -> Option<PathBuf> {
    window.dialog().file().set_parent(&window).blocking_pick_folder()?.into_path().ok()
}

#[tauri::command]
async fn scan(root: PathBuf) -> Result<engine::Report, String> {
    let result = tauri::async_runtime::spawn_blocking(move || engine::scan(&root)).await.map_err(|e| e.to_string())?;
    result.map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "setup.not_server".into() } else { e.to_string() })
}

#[tauri::command]
async fn save_export(window: tauri::WebviewWindow, contents: String) -> Result<bool, String> {
    let picked = window.dialog().file().set_parent(&window).set_file_name("five_security_beta.json").add_filter("JSON", &["json"]).blocking_save_file();
    let Some(path) = picked else { return Ok(false) };
    std::fs::write(path.into_path().map_err(|e| e.to_string())?, contents).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Only the links this app ships with.
fn listed(url: &str) -> bool {
    url.starts_with("https://") && [include_str!("../../../knowledge/rules.json"), ai::MODELS].iter().any(|list| list.contains(&format!("\"{url}\"")))
}

#[tauri::command]
fn open_link(app: tauri::AppHandle, url: String) -> Result<(), String> {
    if !listed(&url) {
        return Err("unknown link".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

fn folder(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct Ai {
    settings: ai::Settings,
    providers: Vec<ai::Provider>,
    keys: Vec<&'static str>,
    /// US dollars this month.
    spent: f64,
}

#[tauri::command(async)]
fn ai_state(app: tauri::AppHandle) -> Result<Ai, String> {
    let folder = folder(&app)?;
    Ok(Ai { settings: ai::load(&folder.join("ai.json")), providers: ai::providers(&folder), keys: ai::keys(), spent: spend::spent(&folder) })
}

#[tauri::command(async)]
fn ai_save(app: tauri::AppHandle, settings: ai::Settings) -> Result<(), String> {
    let folder = folder(&app)?;
    settings.check(&ai::providers(&folder))?;
    ai::save(&folder.join("ai.json"), &settings)
}

#[tauri::command(async)]
fn key_save(provider: String, key: String) -> Result<(), String> {
    let (entry, key) = (ai::key_entry(&provider)?, key.trim());
    if !key.is_empty() {
        return entry.set_password(key).map_err(|e| e.to_string());
    }
    match entry.delete_credential() {
        Err(e) if !matches!(e, keyring::Error::NoEntry) => Err(e.to_string()),
        _ => Ok(()),
    }
}

struct Change {
    path: PathBuf,
    old: String,
    new: String,
}

/// One finding the user saw in the preview, with the provider and model named there.
struct Job {
    /// Gone once it is sent.
    draft: Option<Draft>,
    message: String,
    choice: ai::Choice,
    /// Ask again although the answer is known.
    fresh: bool,
    fixed: Option<Change>,
}

#[derive(Default)]
struct Jobs {
    all: Vec<Job>,
    applied: Option<Change>,
}

#[derive(serde::Deserialize)]
struct Target {
    dir: PathBuf,
    file: String,
    rule: String,
    detail: String,
    line: usize,
    answer: String,
}

#[derive(serde::Serialize)]
struct Sendable {
    id: usize,
    message: String,
    /// US dollars, 0 for a known answer. `most` holds the second try.
    likely: f64,
    most: f64,
    known: bool,
}

#[derive(serde::Serialize)]
struct Drafted {
    model: String,
    items: Vec<Result<Sendable, String>>,
}

#[derive(serde::Serialize)]
struct Fix {
    file: String,
    start: usize,
    diff: Vec<(char, String)>,
}

#[derive(serde::Serialize)]
struct Judged {
    #[serde(flatten)]
    verdict: Verdict,
    fix: Option<Fix>,
}

#[tauri::command(async)]
fn ai_draft(app: tauri::AppHandle, jobs: State<Mutex<Jobs>>, root: PathBuf, targets: Vec<Target>, deep: bool, fresh: bool, language: judge::Language) -> Result<Drafted, String> {
    let folder = folder(&app)?;
    let choice = ai::load::<ai::Settings>(&folder.join("ai.json")).choice(&ai::providers(&folder), deep)?;
    let mut scans = HashMap::new();
    let drafts: Vec<Result<(String, Draft), &str>> = targets
        .iter()
        .map(|t| {
            let scan = scans.entry(&t.dir).or_insert_with(|| Scanned::new(&root, &t.dir)).clone()?;
            let draft = scan.draft(&t.file, &t.rule, &t.detail, t.line)?;
            Ok((judge::message(&draft, &t.answer, language), draft))
        })
        .collect();
    let mut jobs = jobs.lock().unwrap();
    jobs.all.iter_mut().for_each(|job| job.draft = None);
    let mut items = Vec::new();
    for draft in drafts {
        items.push(draft.map_err(String::from).map(|(message, draft)| {
            let known = !fresh && spend::kept(&folder, &choice, judge::version(&draft.rule), &message).is_file();
            let (likely, most) = if known { (0.0, 0.0) } else { spend::expected(&choice, &message) };
            let most = 2.0 * most;
            jobs.all.push(Job { draft: Some(draft), message: message.clone(), choice: choice.clone(), fresh, fixed: None });
            Sendable { id: jobs.all.len() - 1, message, likely, most, known }
        }));
    }
    Ok(Drafted { model: choice.model.id, items })
}

#[tauri::command(async)]
fn ai_ask(app: tauri::AppHandle, jobs: State<Mutex<Jobs>>, id: usize) -> Result<Judged, String> {
    let (draft, message, choice, fresh) = {
        let mut jobs = jobs.lock().unwrap();
        let job = jobs.all.get_mut(id).ok_or("fix.failed")?;
        (job.draft.take().ok_or("fix.failed")?, job.message.clone(), job.choice.clone(), job.fresh)
    };
    let Weighed { verdict, fixed, .. } = ai::judge(&folder(&app)?, &choice, &draft, &message, fresh)?;
    let fix = fixed.as_ref().map(|f| Fix { file: f.file.clone(), start: f.start, diff: f.diff.clone() });
    jobs.lock().unwrap().all[id].fixed = fixed.map(|f| Change { path: f.path, old: f.old, new: f.new });
    Ok(Judged { verdict, fix })
}

#[tauri::command]
fn ai_stop() {
    ai::stop();
}

/// Settings and kept answers. What was spent this month stays, or the limit could be reset.
#[tauri::command(async)]
fn ai_clear(app: tauri::AppHandle) -> Result<(), String> {
    spend::clear(&folder(&app)?)
}

#[tauri::command(async)]
fn fix_apply(app: tauri::AppHandle, jobs: State<Mutex<Jobs>>, id: usize) -> Result<PathBuf, String> {
    apply(&mut jobs.lock().unwrap(), &folder(&app)?.join("backups"), id)
}

/// The fix stays until it is written, so the user can try again after an error.
fn apply(jobs: &mut Jobs, backups: &Path, id: usize) -> Result<PathBuf, String> {
    let change = jobs.all.get(id).and_then(|job| job.fixed.as_ref()).ok_or("fix.failed")?;
    let backup = back_up(backups, change)?;
    swap(&change.path, &change.old, &change.new)
        .map_err(|e| if e.starts_with("fix.partial|") { format!("{e}\n{}", backup.display()) } else { e })?;
    jobs.applied = jobs.all[id].fixed.take();
    Ok(backup)
}

#[tauri::command(async)]
fn fix_undo(jobs: State<Mutex<Jobs>>) -> Result<(), String> {
    let mut jobs = jobs.lock().unwrap();
    let change = jobs.applied.as_ref().ok_or("fix.failed")?;
    swap(&change.path, &change.new, &change.old)?;
    jobs.applied = None;
    Ok(())
}

/// Outside the server folder, where a manifest glob would load the copy.
fn back_up(folder: &Path, change: &Change) -> Result<PathBuf, String> {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let name = change.path.file_name().unwrap_or_default().to_string_lossy();
    let backup = folder.join(format!("{stamp}_{name}"));
    let write = || {
        std::fs::create_dir_all(folder)?;
        std::fs::write(&backup, &change.old)?;
        std::fs::write(folder.join(format!("{stamp}_{name}.origin.txt")), change.path.to_string_lossy().as_bytes())
    };
    write().map_err(|e| format!("fix.write|{e}"))?;
    Ok(backup)
}

fn swap(path: &Path, from: &str, to: &str) -> Result<(), String> {
    if std::fs::read(path).map_err(|e| format!("fix.write|{e}"))? != from.as_bytes() {
        return Err("fix.changed".into());
    }
    std::fs::write(path, to).map_err(|e| {
        let key = if std::fs::write(path, from).is_ok() { "fix.write" } else { "fix.partial" };
        format!("{key}|{e}")
    })
}

fn main() {
    tauri::Builder::default()
        .manage(Mutex::new(Jobs::default()))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            pick_folder, scan, save_export, open_link, ai_state, ai_save, key_save, ai_draft, ai_ask, ai_stop, ai_clear, fix_apply, fix_undo
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_listed_links() {
        assert!(listed("https://docs.fivem.net/docs/developers/server-security/"));
        assert!(listed("https://aistudio.google.com/docs/terms"));
        assert!(!listed("https://docs.fivem.net/docs/developers/"));
        assert!(!listed("https://example.invalid/"));
        assert!(!listed("server.lua"));
    }

    #[test]
    fn a_fix_is_backed_up_written_and_taken_back() {
        let dir = std::env::temp_dir().join(format!("five_security_apply_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("server.lua");
        std::fs::write(&path, "old").unwrap();
        let change = Change { path: path.clone(), old: "old".into(), new: "new".into() };
        let backup = back_up(&dir.join("backups"), &change).unwrap();
        assert_eq!(std::fs::read_to_string(backup).unwrap(), "old");
        swap(&path, &change.old, &change.new).unwrap();
        std::fs::write(&path, "edited").unwrap();
        assert_eq!(swap(&path, &change.new, &change.old).unwrap_err(), "fix.changed");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "edited");
        std::fs::write(&path, "new").unwrap();
        swap(&path, &change.new, &change.old).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_fix_that_could_not_be_written_can_be_tried_again() {
        let dir = std::env::temp_dir().join(format!("five_security_retry_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, backups) = (dir.join("server.lua"), dir.join("backups"));
        let fixed = Some(Change { path: path.clone(), old: "old".into(), new: "new".into() });
        let mut jobs = Jobs { all: vec![Job { draft: None, message: String::new(), choice: ai::tests::choice(), fresh: false, fixed }], applied: None };
        assert!(apply(&mut jobs, &backups, 0).unwrap_err().starts_with("fix.write|"));
        assert!(jobs.applied.is_none());
        std::fs::write(&path, "old").unwrap();
        apply(&mut jobs, &backups, 0).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert!(jobs.applied.is_some());
        assert_eq!(apply(&mut jobs, &backups, 0).unwrap_err(), "fix.failed");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
