//! What the AI costs: the estimate, the limit per month and the answers already paid for.

use std::collections::BTreeMap;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use super::{Choice, Model, judge, load, save};

static FILE: Mutex<()> = Mutex::new(());

/// Output tokens of a usual answer, thinking included. Only for the estimate, the limit counts with `max_output`.
const USUAL_OUTPUT: usize = 2000;

pub fn price(model: &Model, input: u64, output: u64) -> f64 {
    (input as f64 * model.input + output as f64 * model.output) / 1e6
}

/// Estimate and highest price of one request. Code has about three bytes per token, never less than two.
pub fn expected(choice: &Choice, message: &str) -> (f64, f64) {
    if choice.free {
        return (0.0, 0.0);
    }
    let (bytes, most) = (judge::SYSTEM.len() + judge::schema().to_string().len() + message.len(), u64::from(choice.model.max_output));
    (price(&choice.model, bytes as u64 / 3, most.min(USUAL_OUTPUT as u64)), price(&choice.model, bytes as u64 / 2, most))
}

/// Year and month in UTC, after http://howardhinnant.github.io/date_algorithms.html#civil_from_days
fn month(seconds: u64) -> String {
    let days = seconds / 86400 + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1460 + day / 36524 - day / 146_096) / 365;
    let shifted = (5 * (day - (365 * year + year / 4 - year / 100)) + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    format!("{}-{month:02}", year + era * 400 + u64::from(month <= 2))
}

fn now() -> String {
    month(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

pub fn spent(folder: &Path) -> f64 {
    load::<BTreeMap<String, f64>>(&folder.join("usage.json")).get(&now()).copied().unwrap_or(0.0)
}

/// A file the app cannot read is no empty one, or the limit would start again at zero.
fn months(file: &Path) -> Result<BTreeMap<String, f64>, String> {
    let wrong = |e: String| format!("ai.usage|{}: {e}", file.display());
    match fs::read_to_string(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        text => serde_json::from_str(&text.map_err(|e| wrong(e.to_string()))?).map_err(|e| wrong(e.to_string())),
    }
}

fn add(folder: &Path, cost: f64, limit: f64) -> Result<(), String> {
    let _one = FILE.lock().map_err(|e| e.to_string())?;
    let file = folder.join("usage.json");
    let mut months = months(&file)?;
    let spent = months.entry(now()).or_insert(0.0);
    if *spent + cost > limit {
        return Err("ai.limit_reached".into());
    }
    *spent = (*spent + cost).max(0.0);
    save(&file, &months)
}

/// Books the highest price before the request and the real one after it, so a crash or a second run cannot pass the limit.
pub fn within<T>(folder: &Path, choice: &Choice, most: f64, send: impl FnOnce() -> Result<(T, f64), String>) -> Result<T, String> {
    if choice.free {
        return Ok(send()?.0);
    }
    add(folder, most, choice.limit)?;
    let result = send();
    let real = result.as_ref().map_or(0.0, |(_, cost)| *cost);
    // If this fails, the highest price stays booked. The answer is paid for either way.
    let _ = add(folder, real - most, f64::INFINITY);
    Ok(result?.0)
}

/// Where the answer to this question is kept. Another rule version, model or prompt is another question.
pub fn kept(folder: &Path, choice: &Choice, version: u64, message: &str) -> PathBuf {
    let mut hash = DefaultHasher::new();
    (judge::SYSTEM, judge::schema().to_string(), version, &choice.provider.id, &choice.model.id, message).hash(&mut hash);
    folder.join("ai-cache").join(format!("{:016x}.json", hash.finish()))
}

pub fn clear(folder: &Path) -> Result<(), String> {
    let gone = |result: std::io::Result<()>| result.or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e.to_string()) });
    gone(fs::remove_dir_all(folder.join("ai-cache")))?;
    gone(fs::remove_file(folder.join("ai.json")))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{choice, folder};
    use super::*;

    #[test]
    fn months_follow_the_calendar() {
        for (seconds, name) in [(0, "1970-01"), (951_782_400, "2000-02"), (951_868_800, "2000-03"), (1_798_761_599, "2026-12"), (1_798_761_600, "2027-01")] {
            assert_eq!(month(seconds), name);
        }
    }

    #[test]
    fn the_limit_stops_before_the_request_and_only_the_real_price_stays() {
        let folder = folder("limit");
        let choice = Choice { limit: 1.0, ..choice() };
        assert_eq!(within(&folder, &choice, 0.9, || Ok(((), 0.3))), Ok(()));
        assert!((spent(&folder) - 0.3).abs() < 1e-9);
        assert_eq!(within::<()>(&folder, &choice, 0.8, || panic!("sent")), Err("ai.limit_reached".into()));
        assert_eq!(within::<()>(&folder, &choice, 0.5, || Err("ai.key_refused".into())), Err("ai.key_refused".into()));
        assert!((spent(&folder) - 0.3).abs() < 1e-9);
        assert_eq!(within(&folder, &Choice { free: true, limit: 0.0, ..choice }, 9.0, || Ok(((), 9.0))), Ok(()));
        assert!((spent(&folder) - 0.3).abs() < 1e-9);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn an_unreadable_sum_stops_the_request_instead_of_starting_at_zero() {
        let folder = folder("usage");
        let choice = Choice { limit: 1.0, ..choice() };
        for broken in ["", "{\"2027-01\": 0."] {
            fs::write(folder.join("usage.json"), broken).unwrap();
            assert!(within::<()>(&folder, &choice, 0.1, || panic!("sent")).unwrap_err().starts_with("ai.usage|"));
            assert_eq!(fs::read_to_string(folder.join("usage.json")).unwrap(), broken);
        }
        fs::remove_file(folder.join("usage.json")).unwrap();
        fs::create_dir(folder.join("usage.json")).unwrap();
        assert!(within::<()>(&folder, &choice, 0.1, || panic!("sent")).unwrap_err().starts_with("ai.usage|"));
        fs::remove_dir(folder.join("usage.json")).unwrap();
        let paid = within(&folder, &choice, 0.5, || {
            fs::write(folder.join("usage.json"), "broken").unwrap();
            Ok(("answer", 0.1))
        });
        assert_eq!(paid, Ok("answer"));
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_estimate_is_below_the_highest_price_and_free_is_free() {
        let (likely, most) = expected(&choice(), &"x".repeat(6000));
        assert!(0.0 < likely && likely < most);
        assert_eq!(expected(&Choice { free: true, ..choice() }, "x"), (0.0, 0.0));
    }

    #[test]
    fn another_model_or_rule_version_is_another_question() {
        let (folder, choice) = (Path::new("x"), choice());
        let mut other = choice.clone();
        other.model.id = "b-model".into();
        let all = [kept(folder, &choice, 1, "m"), kept(folder, &choice, 2, "m"), kept(folder, &choice, 1, "n"), kept(folder, &other, 1, "m")];
        assert_eq!(all.iter().collect::<std::collections::HashSet<_>>().len(), 4);
        assert_eq!(all[0], kept(folder, &choice, 1, "m"));
    }
}
