use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use full_moon::ast::{Block, LastStmt, Stmt};
use full_moon::node::Node;
use regex::Regex;

use crate::manifest::{entries, glob_match};
use crate::{Finding, Resource, SourceFile, parse_lua, rules};

/// A chosen folder may be a whole drive.
pub const MAX_FOLDERS: usize = 20_000;

/// FXServer descends into `[category]` folders only. `any` is for a folder that is no server, such as a repository.
pub fn find_resources(dir: &Path, any: bool, seen: &mut HashSet<PathBuf>, out: &mut Vec<PathBuf>, findings: &mut Vec<Finding>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if seen.len() >= MAX_FOLDERS {
            return Ok(());
        }
        if !followed_type(&entry).is_some_and(|t| t.is_dir()) || !first_visit(seen, &path) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if manifest_path(&path).is_some() {
            out.push(path);
        } else if (name.starts_with('[') && name.ends_with(']') || any && !name.starts_with('.') && name != "node_modules")
            && let Err(e) = find_resources(&path, any, seen, out, findings)
        {
            findings.push(Finding::unanalyzable(name, String::new(), 0, e.to_string()));
        }
    }
    Ok(())
}

/// The entry's type with links and junctions followed, as every Windows file API (and so FXServer) follows them.
/// None for a dangling link, which FXServer cannot load either.
fn followed_type(entry: &fs::DirEntry) -> Option<fs::FileType> {
    let kind = entry.file_type().ok()?;
    if kind.is_symlink() { fs::metadata(entry.path()).ok().map(|m| m.file_type()) } else { Some(kind) }
}

fn first_visit(seen: &mut HashSet<PathBuf>, dir: &Path) -> bool {
    seen.insert(fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf()))
}

/// FXServer tries `fxmanifest.lua` first, then `__resource.lua` (`LuaMetaDataLoader.cpp`).
pub fn manifest_path(dir: &Path) -> Option<PathBuf> {
    ["fxmanifest.lua", "__resource.lua"].iter().map(|f| dir.join(f)).find(|p| p.is_file())
}

pub fn read_resource(dir: PathBuf) -> (Resource, Option<Finding>) {
    let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut resource = Resource { name, dir, escrow: false, files: Vec::new(), refs: Vec::new(), oal: false, unlisted: Vec::new(), remote: Vec::new() };
    let finding = fill(&mut resource).err().map(|(file, line, detail)| Finding::unanalyzable(resource.name.clone(), file, line, detail));
    (resource, finding)
}

fn fill(resource: &mut Resource) -> Result<(), (String, usize, String)> {
    let manifest = manifest_path(&resource.dir).ok_or((String::new(), 0, "manifest vanished during the scan".into()))?;
    let manifest_name = manifest.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let (mut all, mut seen) = (Vec::new(), HashSet::new());
    first_visit(&mut seen, &resource.dir);
    list_files(&resource.dir, "", &mut seen, &mut all).map_err(|e| (String::new(), 0, e.to_string()))?;
    // Escrow resources carry a `.fxap` file.
    resource.escrow = all.iter().any(|f| f.to_ascii_lowercase().ends_with(".fxap"));

    let source = fs::read(&manifest).map_err(|e| (manifest_name.clone(), 0, e.to_string()))?;
    let ast = parse_lua(&String::from_utf8_lossy(&source)).map_err(|(line, detail)| (manifest_name.clone(), line, detail))?;

    let mut sides: BTreeMap<&str, (bool, bool, bool)> = BTreeMap::new();
    let mut ignored = Vec::new();
    let entries = entries(&ast);
    // Any value turns it on, and only `fxmanifest.lua` can (`LuaScriptNatives.cpp:396-402`). The list of natives is the one of GTA V.
    let has = |key: &str| entries.iter().any(|(k, _)| k == key);
    resource.oal = manifest_name == "fxmanifest.lua" && has("use_experimental_fxv2_oal") && !entries.iter().any(|(k, v)| k == "game" && v == "rdr3");
    for (key, value) in &entries {
        let (server, client, script) = match key.as_str() {
            // The stock builder `require`s a webpack config on the server (fivem `webpack_builder.js`).
            "server_script" | "webpack_config" => (true, false, true),
            "shared_script" => (true, true, true),
            "client_script" => (false, true, true),
            "file" | "ui_page" | "loadscreen" => (false, true, false),
            "escrow_ignore" => {
                ignored.push(value.clone());
                continue;
            }
            _ => continue,
        };
        if value.starts_with('@') {
            resource.refs.push(value.clone());
            continue;
        }
        if matches!(key.as_str(), "ui_page" | "loadscreen") && (value.starts_with("http://") || value.starts_with("https://")) {
            resource.remote.push((key.clone(), value.clone()));
        }
        for path in all.iter().filter(|p| glob_match(value, p)) {
            let side = sides.entry(path).or_default();
            side.0 |= server;
            side.1 |= client;
            side.2 |= script;
        }
    }
    // FXServer streams everything below `stream/` without a manifest entry (fivem `ResourceStreamComponent.cpp:189`).
    for path in all.iter().filter(|p| rules::streamed(p)) {
        sides.entry(path).or_default().1 = true;
    }

    follow_modules(resource, &all, &mut sides);

    resource.unlisted = all
        .iter()
        .filter(|p| !sides.contains_key(p.as_str()) && !(resource.escrow && encrypted_type(p, false)))
        .filter(|p| !matches!(p.as_str(), "fxmanifest.lua" | "__resource.lua"))
        .filter(|p| !p.split('/').any(|part| part == "node_modules") || p.ends_with("node_modules/fivem-monitor/package.json"))
        .map(|p| SourceFile { path: p.clone(), server: false, client: false, script: false, encrypted: false })
        .collect();
    resource.files = sides
        .into_iter()
        .map(|(path, (server, client, script))| SourceFile {
            encrypted: resource.escrow && encrypted_type(path, script) && !ignored.iter().any(|pat| glob_match(pat, path)),
            path: path.to_string(),
            server,
            client,
            script,
        })
        .collect();
    resource.refs.sort();
    resource.refs.dedup();
    Ok(())
}

/// A client only gets the files its manifest sends (docs.fivem.net, Resource Manifest, `files`), whatever a shared script requires.
fn follow_modules<'a>(resource: &Resource, all: &'a [String], sides: &mut BTreeMap<&'a str, (bool, bool, bool)>) {
    let mut queue: Vec<&str> = sides.iter().filter(|(p, s)| s.2 && p.ends_with(".lua")).map(|(p, _)| *p).collect();
    while let Some(path) = queue.pop() {
        let (server, client, _) = sides[path];
        let Ok(source) = fs::read(resource.dir.join(path)) else { continue };
        for (on_server, on_client, name) in modules(&String::from_utf8_lossy(&source)) {
            let Some(target) = module(all.iter().map(String::as_str), &name, &resource.name) else { continue };
            let was = sides.get(target).copied().unwrap_or_default();
            let (server, client) = (server && on_server, client && on_client && was.1);
            let now = (was.0 || server, was.1, true);
            if (server || client) && now != was {
                sides.insert(target, now);
                queue.push(target);
            }
        }
    }
}

/// `package.path` and the `@resource` prefix: overextended/cfxlua-require 0961b740, `init.lua:55` and `:66`, used by ox_lib.
pub fn module<'a>(mut files: impl Iterator<Item = &'a str> + Clone, name: &str, own: &str) -> Option<&'a str> {
    let path = name.replace('.', "/");
    let path = match path.strip_prefix('@') {
        Some(other) => other.strip_prefix(own)?.strip_prefix('/')?,
        None => &path,
    };
    let (file, folder) = (format!("{path}.lua"), format!("{path}/init.lua"));
    files.clone().find(|f| *f == file).or_else(|| files.find(|f| *f == folder))
}

fn modules(source: &str) -> Vec<(bool, bool, String)> {
    static LOADS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"\b(?:require|loadfile|dofile|(?:lib|xLib) ?\. ?load)[ ()]*["']([^"'\n]+)["']"#).unwrap());
    let mut out = Vec::new();
    if !["require", "loadfile", "dofile", "lib.load", "Lib.load"].iter().any(|w| source.contains(w)) {
        return out;
    }
    let mut add = |text: &str, server: bool, client: bool| out.extend(LOADS.captures_iter(text).map(|c| (server, client, c[1].to_string())));
    let Ok(ast) = parse_lua(source) else {
        add(source, true, true);
        return out;
    };
    let ends = |b: &Block| matches!(b.last_stmt(), Some(LastStmt::Return(_)));
    let (mut server, mut client) = (true, true);
    for stmt in ast.nodes().stmts() {
        let Stmt::If(s) = stmt else {
            add(&code(stmt), server, client);
            continue;
        };
        let Some(first) = side(&code(s.condition())) else {
            add(&code(stmt), server, client);
            continue;
        };
        add(&code(s.block()), server && first, client && !first);
        for other in s.else_if().into_iter().flatten().map(|e| e.block()).chain(s.else_block()) {
            add(&code(other), server && !first, client && first);
        }
        if ends(s.block()) {
            (server, client) = (server && !first, client && first);
        }
    }
    if let Some(last) = ast.nodes().last_stmt() {
        add(&code(last), server, client);
    }
    out
}

fn code(node: &impl Node) -> String {
    node.tokens().map(|t| t.token().to_string()).collect::<Vec<_>>().join(" ")
}

fn side(condition: &str) -> Option<bool> {
    let text: String = condition.chars().filter(|c| !c.is_whitespace() && !matches!(c, '(' | ')')).collect();
    match text.replace('"', "'").as_str() {
        "IsDuplicityVersion" | "lib.context=='server'" => Some(true),
        "notIsDuplicityVersion" | "lib.context=='client'" => Some(false),
        _ => None,
    }
}

/// Escrow encrypts Lua, YFT, YDD and YDR (docs.fivem.net, Asset Escrow), and JS only as a script.
fn encrypted_type(path: &str, script: bool) -> bool {
    let ext = Path::new(path).extension().unwrap_or_default().to_ascii_lowercase();
    matches!(ext.to_str(), Some("lua" | "yft" | "ydd" | "ydr")) || (script && ext == "js")
}

fn list_files(dir: &Path, prefix: &str, seen: &mut HashSet<PathBuf>, out: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Some(kind) = followed_type(&entry) else { continue };
        let rel = format!("{prefix}{}", entry.file_name().to_string_lossy());
        if kind.is_dir() {
            if entry.file_name() != ".git" && first_visit(seen, &entry.path()) {
                list_files(&entry.path(), &format!("{rel}/"), seen, out)?;
            }
        } else if kind.is_file() {
            out.push(rel);
        }
    }
    Ok(())
}
