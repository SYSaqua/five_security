//! One interface for every provider. A new one is a file with an `ask`, a line in `ADAPTERS` and its models in `models.json`.

mod gemini;
mod groq;
pub mod judge;
#[cfg(test)]
mod measure;
pub mod spend;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use engine::fix::Draft;
use judge::Weighed;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MODELS: &str = include_str!("../../models.json");

struct Request<'a> {
    key: &'a str,
    model: &'a Model,
    system: &'a str,
    message: &'a str,
    schema: &'a Value,
}

/// Tokens as the provider bills them, thinking included.
#[derive(Debug, PartialEq)]
pub struct Reply {
    pub text: String,
    pub input: u64,
    pub output: u64,
}

#[derive(Debug, PartialEq)]
enum Refusal {
    /// Why, and the seconds the provider asks for.
    Wait(&'static str, Option<u64>),
    Stop(String),
}

struct Adapter {
    id: &'static str,
    base: &'static str,
    ask: fn(&str, &Request) -> Result<Reply, Refusal>,
}

const ADAPTERS: [Adapter; 2] = [
    Adapter { id: "gemini", base: "https://generativelanguage.googleapis.com", ask: gemini::ask },
    Adapter { id: "groq", base: "https://api.groq.com", ask: groq::ask },
];

#[derive(Clone, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    /// US dollars per million tokens.
    pub input: f64,
    pub output: f64,
    pub max_output: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub models: Vec<Model>,
    pub links: Vec<String>,
}

#[derive(Deserialize)]
struct Catalog {
    providers: Vec<Provider>,
}

/// A `models.json` in the app folder wins, so a model that was shut down can be replaced without a new version.
pub fn providers(folder: &Path) -> Vec<Provider> {
    let read = |text: &str| serde_json::from_str::<Catalog>(text).ok().filter(|c| c.providers.iter().all(|p| !p.models.is_empty()));
    let own = fs::read_to_string(folder.join("models.json")).ok().and_then(|text| read(&text));
    let mut providers = own.or_else(|| read(MODELS)).map_or(Vec::new(), |c| c.providers);
    providers.retain(|p| ADAPTERS.iter().any(|a| a.id == p.id));
    providers
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Empty: no AI.
    pub provider: String,
    pub fast: String,
    pub deep: String,
    /// The account has no billing, so nothing costs money.
    pub free: bool,
    /// US dollars per month.
    pub limit: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { provider: String::new(), fast: String::new(), deep: String::new(), free: false, limit: 1.0 }
    }
}

/// What a finding is sent to, fixed when the user sees the preview.
#[derive(Clone)]
pub struct Choice {
    pub provider: Provider,
    pub model: Model,
    pub free: bool,
    pub limit: f64,
}

impl Settings {
    /// One model set counts for both checks, none means the first of the provider.
    pub fn choice(&self, providers: &[Provider], deep: bool) -> Result<Choice, String> {
        let provider = providers.iter().find(|p| p.id == self.provider).ok_or("ai.off")?;
        let [first, second] = if deep { [&self.deep, &self.fast] } else { [&self.fast, &self.deep] };
        let id = if first.is_empty() { second } else { first };
        let model = provider.models.iter().find(|m| id.is_empty() || m.id == *id).ok_or("ai.model")?;
        Ok(Choice { provider: provider.clone(), model: model.clone(), free: self.free, limit: self.limit })
    }

    pub fn check(&self, providers: &[Provider]) -> Result<(), String> {
        if !self.provider.is_empty() {
            self.choice(providers, false)?;
            self.choice(providers, true)?;
        }
        if (0.0..=1000.0).contains(&self.limit) { Ok(()) } else { Err("ai.bad_limit".into()) }
    }
}

pub fn load<T: DeserializeOwned + Default>(file: &Path) -> T {
    fs::read_to_string(file).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub fn save<T: Serialize>(file: &Path, value: &T) -> Result<(), String> {
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    // A crash while writing must not cut off the old file.
    let new = file.with_extension("new");
    file.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&new, text)).and_then(|()| fs::rename(&new, file)).map_err(|e| format!("ai.write|{e}"))
}

pub fn key_entry(provider: &str) -> Result<keyring::Entry, String> {
    let adapter = ADAPTERS.iter().find(|a| a.id == provider).ok_or("ai.off")?;
    keyring::Entry::new("five_security", adapter.id).map_err(|e| e.to_string())
}

pub fn keys() -> Vec<&'static str> {
    ADAPTERS.iter().map(|a| a.id).filter(|id| key_entry(id).is_ok_and(|e| e.get_password().is_ok())).collect()
}

static STOP: AtomicBool = AtomicBool::new(false);

pub fn stop() {
    STOP.store(true, Ordering::Relaxed);
}

/// A kept answer is checked again like a new one, because the code around it may have changed.
pub fn judge(folder: &Path, choice: &Choice, draft: &Draft, message: &str, fresh: bool) -> Result<Weighed, String> {
    let kept = spend::kept(folder, choice, judge::version(&draft.rule), message);
    if !fresh && let Some(weighed) = fs::read_to_string(&kept).ok().and_then(|text| judge::weigh(draft, text).ok()) {
        return Ok(weighed);
    }
    let adapter = ADAPTERS.iter().find(|a| a.id == choice.provider.id).ok_or("ai.off")?;
    let key = key_entry(adapter.id)?.get_password().map_err(|_| "ai.no_key")?;
    STOP.store(false, Ordering::Relaxed);
    let weighed = judge::judge(draft, message, |message| {
        if STOP.load(Ordering::Relaxed) {
            return Err("ai.stopped".into());
        }
        let request = Request { key: &key, model: &choice.model, system: judge::SYSTEM, message, schema: &judge::schema() };
        spend::within(folder, choice, spend::expected(choice, message).1, || {
            let reply = patient(|| (adapter.ask)(adapter.base, &request), pause)?;
            Ok((reply.text, spend::price(&choice.model, reply.input, reply.output)))
        })
    })?;
    // Without the cache the next question costs again, nothing else.
    let _ = fs::create_dir_all(folder.join("ai-cache")).and_then(|()| fs::write(kept, &weighed.answer));
    Ok(weighed)
}

const TRIES: u32 = 4;
const LONGEST: u64 = 90;

fn patient(mut send: impl FnMut() -> Result<Reply, Refusal>, pause: impl Fn(u64) -> bool) -> Result<Reply, String> {
    for n in 0..TRIES {
        let (why, asked) = match send() {
            Ok(reply) => return Ok(reply),
            Err(Refusal::Stop(why)) => return Err(why),
            Err(Refusal::Wait(why, asked)) => (why, asked),
        };
        // A quota per minute needs more than a few seconds.
        let seconds = asked.unwrap_or(4 << (2 * n));
        if n + 1 == TRIES || seconds > LONGEST {
            return Err(why.into());
        }
        if !pause(seconds) {
            return Err("ai.stopped".into());
        }
    }
    unreachable!("the last try returns")
}

/// False if the user stopped meanwhile.
fn pause(seconds: u64) -> bool {
    for _ in 0..seconds * 5 {
        if STOP.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    true
}

/// Sends the body and gives the answer of a 200, else a key the interface knows.
fn post(url: &str, headers: &[(&str, &str)], body: &Value) -> Result<Value, Refusal> {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

    let offline = |e: ureq::Error| Refusal::Stop(format!("ai.offline|{e}"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(90)))
        .http_status_as_error(false)
        // A redirect would carry the code to another host.
        .max_redirects(0)
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into();
    let request = headers.iter().fold(agent.post(url).header("Content-Type", "application/json"), |r, (name, value)| r.header(*name, *value));
    let mut response = request.send(body.to_string()).map_err(offline)?;
    let status = response.status().as_u16();
    let seconds = response.headers().get("retry-after").and_then(|v| v.to_str().ok()?.parse::<f64>().ok()).map(|s| s.ceil() as u64);
    let text = response.body_mut().with_config().limit(4 << 20).read_to_string().map_err(offline)?;
    let json: Value = serde_json::from_str(&text).unwrap_or_default();
    let why = match status {
        200 => return Ok(json),
        429 => return Err(Refusal::Wait("ai.quota", seconds)),
        503 => return Err(Refusal::Wait("ai.busy", seconds)),
        401 | 403 => "ai.key_refused".into(),
        // Google answers a wrong key with 400.
        400 if text.contains("API_KEY_INVALID") || text.contains("API key not valid") => "ai.key_refused".into(),
        402 => "ai.credit".into(),
        404 => "ai.model".into(),
        413 => "fix.too_long".into(),
        _ => format!("ai.http|{status} {}", json["error"]["message"].as_str().unwrap_or_default().chars().take(300).collect::<String>()),
    };
    Err(Refusal::Stop(why))
}

#[cfg(test)]
pub mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    use serde_json::json;

    use super::*;

    /// A server for one request: gives its address, then the head and body it received.
    pub fn serve(status: &str, reply: String) -> (String, JoinHandle<(String, Value)>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let status = status.to_string();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let (mut head, mut length) = (String::new(), 0);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                if line == "\r\n" {
                    break;
                }
                head += &line;
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).unwrap();
            write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
            (head.to_ascii_lowercase(), serde_json::from_slice(&body).unwrap())
        });
        (base, server)
    }

    pub fn choice() -> Choice {
        Choice { provider: Provider { id: "test".into(), name: "Test".into(), models: Vec::new(), links: Vec::new() }, model: model(), free: false, limit: 1.0 }
    }

    pub fn folder(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("five_security_ai_{}_{name}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    pub fn model() -> Model {
        Model { id: "a-model".into(), input: 1.0, output: 2.0, max_output: 100 }
    }

    pub(super) fn request<'a>(model: &'a Model, schema: &'a Value) -> Request<'a> {
        Request { key: "test-key", model, system: "the rules", message: "the message", schema }
    }

    #[test]
    fn errors_become_keys_the_interface_knows() {
        let error = |status: &str, reply: &str| {
            let (base, server) = serve(status, reply.into());
            let result = post(&base, &[], &json!({}));
            server.join().unwrap();
            match result.unwrap_err() {
                Refusal::Stop(why) => why,
                Refusal::Wait(why, seconds) => format!("{why} {seconds:?}"),
            }
        };
        assert_eq!(error("400 Bad Request", r#"{"error":{"message":"API key not valid."}}"#), "ai.key_refused");
        assert_eq!(error("401 Unauthorized", "{}"), "ai.key_refused");
        assert_eq!(error("402 Payment Required", "{}"), "ai.credit");
        assert_eq!(error("404 Not Found", "{}"), "ai.model");
        assert_eq!(error("429 Too Many Requests\r\nRetry-After: 7", "{}"), "ai.quota Some(7)");
        assert_eq!(error("503 Service Unavailable", "{}"), "ai.busy None");
        assert_eq!(error("500 Error", r#"{"error":{"message":"broken"}}"#), "ai.http|500 broken");
        assert!(matches!(post("http://127.0.0.1:1", &[], &json!({})), Err(Refusal::Stop(why)) if why.starts_with("ai.offline|")));
    }

    #[test]
    fn waits_as_long_as_the_provider_asks_but_not_forever() {
        let run = |refusals: &[Option<u64>], keep: bool| {
            let (waited, mut left) = (std::cell::RefCell::new(Vec::new()), refusals.iter());
            let reply = || Reply { text: "{}".into(), input: 1, output: 1 };
            let result = patient(|| left.next().map_or_else(|| Ok(reply()), |s| Err(Refusal::Wait("ai.quota", *s))), |s| {
                waited.borrow_mut().push(s);
                keep
            });
            (result.map(|r| r.text), waited.into_inner())
        };
        assert_eq!(run(&[Some(7), None], true), (Ok("{}".into()), vec![7, 16]));
        assert_eq!(run(&[None; 9], true), (Err("ai.quota".into()), vec![4, 16, 64]));
        assert_eq!(run(&[Some(3600)], true), (Err("ai.quota".into()), vec![]));
        assert_eq!(run(&[Some(5)], false), (Err("ai.stopped".into()), vec![5]));
    }

    #[test]
    #[ignore]
    fn every_provider_refuses_a_wrong_key() {
        for adapter in &ADAPTERS {
            let wrong = Request { key: "invalid", model: &model(), system: "s", message: "m", schema: &judge::schema() };
            assert_eq!((adapter.ask)(adapter.base, &wrong), Err(Refusal::Stop("ai.key_refused".into())), "{}", adapter.id);
        }
    }

    #[test]
    fn the_model_list_is_readable_and_an_own_one_wins() {
        let folder = folder("models");
        let shipped = providers(&folder);
        assert_eq!(shipped.iter().map(|p| &*p.id).collect::<Vec<_>>(), ADAPTERS.map(|a| a.id));
        assert!(shipped.iter().flat_map(|p| &p.links).all(|url| url.starts_with("https://")));
        fs::write(folder.join("models.json"), MODELS.replace(&shipped[0].models[0].id, "a-newer-model")).unwrap();
        assert_eq!(providers(&folder)[0].models[0].id, "a-newer-model");
        fs::write(folder.join("models.json"), "broken").unwrap();
        assert_eq!(providers(&folder)[0].models[0].id, shipped[0].models[0].id);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn one_model_counts_for_both_checks() {
        let all = providers(Path::new("nowhere"));
        let [first, second] = [0, 1].map(|i| all[0].models[i].id.clone());
        let pick = |fast: &str, deep: &str, thorough| Settings { provider: all[0].id.clone(), fast: fast.into(), deep: deep.into(), ..Settings::default() }.choice(&all, thorough).map(|c| c.model.id);
        assert_eq!(pick("", "", true).unwrap(), first);
        assert_eq!(pick("", &second, false).unwrap(), second);
        assert_eq!((pick(&first, &second, false).unwrap(), pick(&first, &second, true).unwrap()), (first, second));
        assert_eq!(pick("gone", "", false).unwrap_err(), "ai.model");
        assert_eq!(Settings::default().choice(&all, false).err().unwrap(), "ai.off");
        assert!(Settings::default().check(&all).is_ok());
        assert!(Settings { limit: f64::NAN, ..Settings::default() }.check(&all).is_err());
    }
}
