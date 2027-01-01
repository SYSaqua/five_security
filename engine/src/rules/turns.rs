use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use super::ast::ends;
use super::flow::{join, spelled};
use super::ir::{Call, E, Func, Op, S};
use super::{FRAME, SERVER_TICK, sec03};
use crate::Severity::{self, High, Info, Low};

pub struct Found {
    pub rule: &'static str,
    pub severity: Severity,
    pub certain: bool,
    pub file: usize,
    pub byte: usize,
    pub key: &'static str,
}

const DEPTH: usize = 12;
const LEVELS: usize = 32;
const GLOBAL: usize = usize::MAX;

pub fn check(client: bool, files: &[(usize, &[S])], sent: &HashSet<(usize, usize)>) -> Vec<Found> {
    let mut names = Names::default();
    files.iter().for_each(|(file, body)| names.collect(*file, body, true));
    let mut w = Walk { names, client, found: Vec::new() };
    files.iter().for_each(|(file, body)| w.function(*file, body, Turn::default()));
    if !client {
        w.growing(files, sent);
        files.iter().for_each(|(file, body)| w.missing(*file, body));
    }
    w.found
}

#[derive(Default)]
struct Names<'a> {
    functions: HashMap<(usize, String), Option<(usize, &'a Func)>>,
    aliases: HashMap<(usize, String), Option<String>>,
    locals: HashSet<(usize, String)>,
    players: HashSet<(usize, String)>,
    foreign: HashSet<(usize, String)>,
    tables: Vec<(usize, String)>,
    fixed: HashSet<(usize, String)>,
    does: RefCell<HashMap<(*const Func, Act), bool>>,
    iterates: RefCell<HashMap<*const Func, Option<usize>>>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Act {
    Query,
    Player,
    Cost(&'static str),
}

const COSTS: &[(&str, Severity)] =
    &[("perf03.server_event", High), ("perf03.export", Low), ("perf03.pool", Low), ("perf03.event", Low), ("perf03.nui", Info)];

fn cost(name: &str) -> Option<&'static str> {
    let method = name.rsplit('.').next().unwrap_or_default();
    Some(match name {
        "TriggerServerEvent" | "TriggerLatentServerEvent" => "perf03.server_event",
        "TriggerEvent" => "perf03.event",
        "SendNUIMessage" | "SendNuiMessage" => "perf03.nui",
        "GetGamePool" | "FindFirstObject" | "FindFirstPed" | "FindFirstVehicle" | "FindFirstPickup" => "perf03.pool",
        // They cross into the framework's resource (es_extended `client/compat.lua`).
        n if (n.starts_with("ESX.Game.") || n.starts_with("QBCore.Functions.")) && ["GetClosest", "GetVehicles", "GetObjects", "GetPeds", "GetPlayers"].iter().any(|p| method.starts_with(p)) => "perf03.pool",
        n if n.starts_with("exports.") && !sec03::query(n) => "perf03.export",
        _ => return None,
    })
}

fn acts(name: &str, act: Act) -> bool {
    match act {
        Act::Query => sec03::query(name),
        Act::Player => ends(name, "GetPlayerFromId") || ends(name, "Functions.GetPlayer") || name == "exports.qbx_core.GetPlayer",
        Act::Cost(key) => cost(name) == Some(key),
    }
}

fn calls<'a>(e: &'a E, out: &mut Vec<&'a Call>) {
    e.each(&mut |e| {
        if let E::Call(c) = e {
            out.push(c);
        }
    });
}

fn calls_in<'a>(body: &'a [S], out: &mut Vec<&'a Call>) {
    for s in body {
        s.exprs().into_iter().for_each(|e| calls(e, out));
        s.blocks().into_iter().for_each(|b| calls_in(b, out));
    }
}

fn exits(body: &[S], inner: bool) -> bool {
    body.iter().any(|s| match s {
        S::Return(_) => true,
        S::Break | S::Goto(_) => !inner,
        S::Loop(..) | S::For(..) | S::Each(..) => s.blocks().into_iter().any(|b| exits(b, true)),
        _ => s.blocks().into_iter().any(|b| exits(b, inner)),
    })
}

fn assigned(body: &[S], out: &mut HashSet<String>) {
    for s in body {
        if let S::Assign(targets, ..) = s {
            out.extend(targets.iter().filter_map(spelled));
        }
        s.blocks().into_iter().for_each(|b| assigned(b, out));
    }
}

fn written(e: &E) -> Option<&Func> {
    if let E::Func(f) = e { Some(f) } else { None }
}

fn is_wait(name: &str) -> bool {
    matches!(name, "Wait" | "Citizen.Wait")
}

impl<'a> Names<'a> {
    fn collect(&mut self, file: usize, body: &'a [S], top: bool) {
        for s in body {
            match s {
                S::Local(names, values, _) => {
                    for (i, n) in names.iter().enumerate() {
                        self.locals.insert((file, n.to_string()));
                        let target = values.get(i).and_then(spelled);
                        self.aliases.entry((file, n.to_string())).and_modify(|old| *old = old.take().filter(|o| target.as_ref() == Some(o))).or_insert(target);
                    }
                    names.iter().zip(values).for_each(|(n, v)| self.define(file, n.to_string(), v, top));
                }
                S::LocalFunc(n, f) => {
                    self.locals.insert((file, n.to_string()));
                    self.function(file, n.to_string(), f);
                }
                S::Assign(targets, values, _) => {
                    for (t, v) in targets.iter().zip(values) {
                        if let Some(path) = spelled(t) {
                            self.define(file, path, v, top);
                        }
                    }
                }
                _ => {}
            }
            s.exprs().into_iter().for_each(|e| {
                e.each(&mut |e| {
                    if let E::Func(f) = e {
                        self.collect(file, &f.body, false);
                    }
                });
            });
            if let S::LocalFunc(_, f) = s {
                self.collect(file, &f.body, false);
            }
            s.blocks().into_iter().for_each(|b| self.collect(file, b, false));
        }
    }

    fn key(&self, file: usize, path: String) -> (usize, String) {
        let root = path.split('.').next().unwrap_or_default().to_string();
        (if self.locals.contains(&(file, root)) { file } else { GLOBAL }, path)
    }

    fn function(&mut self, file: usize, path: String, f: &'a Func) {
        let key = self.key(file, path);
        self.functions.entry(key).and_modify(|old| *old = None).or_insert(Some((file, f)));
    }

    fn define(&mut self, file: usize, path: String, v: &'a E, top: bool) {
        match v {
            E::Func(f) => self.function(file, path, f),
            E::Table(fields) => {
                if top && fields.is_empty() {
                    let key = self.key(file, path);
                    return self.tables.push(key);
                }
                if top && self.locals.contains(&(file, path.clone())) {
                    self.fixed.insert((file, path.clone()));
                }
                for (k, v) in fields {
                    if let Some(E::Str(k)) = k {
                        self.define(file, format!("{path}.{k}"), v, false);
                    }
                }
            }
            E::Call(c) => {
                let name = self.name(file, c);
                if lists_players(&name) {
                    self.players.insert((file, path));
                } else if name.starts_with("exports.") {
                    let key = self.key(file, path);
                    self.foreign.insert(key);
                }
            }
            _ => {}
        }
    }

    fn name(&self, file: usize, c: &Call) -> String {
        let Some(base) = spelled(&c.callee) else { return String::new() };
        self.resolved(file, c.method.as_ref().map_or(base.clone(), |m| join(&base, m).to_string()))
    }

    fn resolved(&self, file: usize, path: String) -> String {
        let root = path.split('.').next().unwrap_or_default();
        match self.aliases.get(&(file, root.to_string())) {
            Some(Some(alias)) => format!("{}{}", alias.strip_prefix("_G.").unwrap_or(alias), &path[root.len()..]),
            _ => path,
        }
    }

    fn own(&self, file: usize, name: &str) -> Option<(usize, &'a Func)> {
        let get = |file| self.functions.get(&(file, name.to_string()));
        *get(file).or_else(|| get(GLOBAL))?
    }

    fn does(&self, file: usize, c: &Call, act: Act, depth: usize) -> bool {
        let name = self.name(file, c);
        let Some((at, f)) = self.own(file, &name) else { return acts(&name, act) };
        let key = (f as *const Func, act);
        if let Some(known) = self.does.borrow().get(&key) {
            return *known;
        }
        if depth == 0 {
            return false;
        }
        self.does.borrow_mut().insert(key, false);
        let does = self.block(at, &f.body, act, depth - 1) == Some(true);
        self.does.borrow_mut().insert(key, does);
        does
    }

    fn any(&self, file: usize, e: &E, act: Act, depth: usize) -> bool {
        let mut found = Vec::new();
        calls(e, &mut found);
        found.into_iter().any(|c| self.does(file, c, act, depth))
    }

    fn block(&self, file: usize, body: &[S], act: Act, depth: usize) -> Option<bool> {
        body.iter().find_map(|s| self.statement(file, s, act, depth))
    }

    fn statement(&self, file: usize, s: &S, act: Act, depth: usize) -> Option<bool> {
        let any = |e: &E| self.any(file, e, act, depth);
        match s {
            S::Return(values) => Some(values.iter().any(any)),
            S::Break | S::Goto(_) => Some(false),
            S::Do(b) => self.block(file, b, act, depth),
            S::If(arms, rest, _) => {
                if arms.first().is_some_and(|(cond, _)| any(cond)) {
                    return Some(true);
                }
                let ways: Vec<_> = arms.iter().map(|(_, b)| b).chain(rest).map(|b| (b, self.block(file, b, act, depth))).collect();
                let cached = |b: &[S]| matches!(b.last(), Some(S::Return(v)) if v.iter().any(|v| matches!(v, E::Name(_) | E::Index(..))));
                match rest {
                    Some(_) if ways.iter().all(|(_, w)| *w == Some(true)) => Some(true),
                    _ if ways.iter().any(|(b, w)| *w == Some(false) && cached(b)) => Some(false),
                    _ => None,
                }
            }
            S::Loop(None, b, until) => self.block(file, b, act, depth).filter(|done| *done).or_else(|| until.as_ref().is_some_and(any).then_some(true)),
            _ => s.exprs().into_iter().any(any).then_some(true),
        }
    }

    fn iterates(&self, f: &Func) -> Option<usize> {
        fn inside(body: &[S], looped: bool, params: &[super::ir::Name]) -> Option<usize> {
            body.iter().find_map(|s| {
                let turns = looped || matches!(s, S::For(..) | S::Each(..));
                let mut found = Vec::new();
                if looped {
                    s.exprs().into_iter().for_each(|e| calls(e, &mut found));
                }
                let hit = found.into_iter().find_map(|c| match &c.callee {
                    E::Name(n) if c.method.is_none() => params.iter().position(|p| p == n),
                    _ => None,
                });
                hit.or_else(|| s.blocks().into_iter().find_map(|b| inside(b, turns, params)))
            })
        }
        *self.iterates.borrow_mut().entry(f).or_insert_with(|| inside(&f.body, false, &f.params))
    }
}

fn lists_players(name: &str) -> bool {
    ["GetPlayers", "GetExtendedPlayers", "GetQBPlayers"].contains(&name.rsplit('.').next().unwrap_or_default())
}

#[derive(Clone, Copy, Default)]
struct Turn {
    players: bool,
    whole: bool,
    handed: bool,
    floods: bool,
}

struct Walk<'a> {
    names: Names<'a>,
    client: bool,
    found: Vec<Found>,
}

impl<'a> Walk<'a> {
    fn add(&mut self, rule: &'static str, severity: Severity, certain: bool, (file, byte): (usize, usize), key: &'static str) {
        self.found.push(Found { rule, severity, certain, file, byte, key });
    }

    fn function(&mut self, file: usize, body: &'a [S], turn: Turn) {
        let (mut found, mut flags) = (Vec::new(), HashSet::new());
        calls_in(body, &mut found);
        for c in found.into_iter().filter(|c| c.args.iter().any(|a| matches!(a, E::Func(_)))) {
            if self.names.does(file, c, Act::Query, DEPTH) {
                c.args.iter().filter_map(written).for_each(|f| assigned(&f.body, &mut flags));
            }
        }
        self.block(file, body, &flags, turn);
    }

    fn block(&mut self, file: usize, body: &'a [S], flags: &HashSet<String>, turn: Turn) {
        for s in body {
            for e in s.exprs() {
                let (mut found, mut functions) = (Vec::new(), Vec::new());
                calls(e, &mut found);
                let mut handed: Option<(&Func, Turn)> = None;
                for c in found {
                    self.call(file, c, turn);
                    if !self.client && c.args.iter().any(|a| written(a).is_some()) {
                        let helper = self.names.own(file, &self.names.name(file, c)).and_then(|(_, f)| self.names.iterates(f));
                        if let Some(f) = helper.and_then(|i| i.checked_sub(usize::from(c.method.is_some()))).and_then(|i| c.args.get(i)).and_then(written) {
                            let players = c.args.iter().any(|a| self.players(file, a));
                            handed = Some((f, Turn { players, whole: true, handed: true, floods: !self.paced(file, &f.body) }));
                        }
                    }
                }
                e.each(&mut |e| functions.extend(written(e)));
                for f in functions {
                    let turn = handed.filter(|(h, _)| std::ptr::eq(*h, f)).map(|(_, turn)| turn);
                    self.function(file, &f.body, turn.unwrap_or_default());
                }
            }
            let mut inner = turn;
            match s {
                S::LocalFunc(_, f) => self.function(file, &f.body, Turn::default()),
                S::Assign(targets, _, byte) if turn.floods && targets.iter().filter_map(spelled).any(|t| t.starts_with("GlobalState.")) => {
                    self.add("PERF-07", Low, true, (file, *byte), "perf07.broadcast");
                }
                S::For(_, start, end, b, _) => {
                    let fixed = matches!((start, end), (E::Num(..), E::Num(..))) || matches!(end, E::Len(list) if self.fixed(file, list));
                    if !fixed {
                        inner = self.turn(file, b, turn, matches!(end, E::Len(list) if self.players(file, list)));
                    }
                }
                S::Each(_, list, b) => {
                    let fixed = match &list[..] {
                        [E::Call(c)] => matches!(&c.args[..], [list] if matches!(list, E::Table(_)) || self.fixed(file, list)),
                        list => list.iter().any(|e| self.fixed(file, e)),
                    };
                    if !fixed {
                        inner = self.turn(file, b, turn, list.iter().any(|e| self.players(file, e)));
                    }
                }
                S::Loop(cond, b, until) => self.ticks(file, cond.as_ref(), b, until.as_ref(), flags),
                _ => {}
            }
            s.blocks().into_iter().for_each(|b| self.block(file, b, flags, inner));
        }
    }

    fn paced(&self, file: usize, body: &[S]) -> bool {
        body.iter().any(|s| matches!(s, S::Expr(E::Call(c)) if is_wait(&self.names.name(file, c))))
    }

    fn turn(&self, file: usize, body: &[S], outer: Turn, players: bool) -> Turn {
        if self.client {
            return outer;
        }
        let whole = !exits(body, false);
        Turn { whole: outer.whole || whole, players: outer.players || players, floods: (outer.floods || whole) && !self.paced(file, body), ..outer }
    }

    fn call(&mut self, file: usize, c: &Call, turn: Turn) {
        if !turn.whole && !turn.players {
            return;
        }
        let name = self.names.name(file, c);
        let at = (file, c.byte);
        if turn.whole && (turn.handed || !sec03::query(&name)) && self.names.does(file, c, Act::Query, DEPTH) {
            self.add("PERF-04", Low, true, at, "perf04.loop");
        }
        if turn.players && self.names.does(file, c, Act::Player, DEPTH) {
            self.add("PERF-07", Low, true, at, "perf07.players");
        }
        if turn.floods && matches!(&*name, "TriggerClientEvent" | "TriggerLatentClientEvent") && matches!(c.args.get(1), Some(E::Num(_, n)) if *n == -1.0) {
            self.add("PERF-07", Low, true, at, "perf07.broadcast");
        }
    }

    fn fixed(&self, file: usize, list: &E) -> bool {
        spelled(list).is_some_and(|p| self.names.fixed.contains(&(file, p)))
    }

    fn players(&self, file: usize, list: &E) -> bool {
        let mut hit = false;
        list.each(&mut |e| {
            hit |= match e {
                E::Call(c) => lists_players(&self.names.name(file, c)),
                e => spelled(e).is_some_and(|p| self.names.players.contains(&(file, p))),
            }
        });
        hit
    }

    fn ticks(&mut self, file: usize, cond: Option<&'a E>, body: &'a [S], until: Option<&'a E>, flags: &HashSet<String>) {
        let tick = if self.client { FRAME } else { SERVER_TICK };
        if let [S::Expr(E::Call(c))] = body
            && is_wait(&self.names.name(file, c))
            && c.args.first().is_none_or(|ms| matches!(ms, E::Num(_, ms) if *ms < tick))
            && let Some(test) = cond.or(until)
        {
            let mut waits = false;
            test.each(&mut |e| waits |= spelled(e).is_some_and(|p| flags.contains(&p)));
            if waits {
                self.add("PERF-01", Low, true, (file, c.byte), "perf01.result");
            }
            return;
        }
        let forever = match (cond, until) {
            (Some(c), _) => matches!(c, E::Bool(true) | E::Num(..)),
            (_, u) => matches!(u, Some(E::Bool(false) | E::Nil)),
        };
        let mut speed = Speed { names: HashSet::new(), tick };
        let mut slower = false;
        self.waits(file, body, &mut speed, &mut slower);
        if !forever || (!slower && speed.names.is_empty() && exits(body, false)) || !self.speeds(file, body, &speed, LEVELS) {
            return;
        }
        let mut hot = Vec::new();
        self.hot(file, body, &speed, false, LEVELS, &mut hot);
        for c in hot {
            let name = self.names.name(file, c);
            if self.client {
                for &(key, severity) in COSTS {
                    let foreign = key == "perf03.export" && self.foreign(file, &name);
                    if foreign || self.names.does(file, c, Act::Cost(key), DEPTH) {
                        self.add("PERF-03", severity, !foreign, (file, c.byte), key);
                        break;
                    }
                }
            }
        }
    }

    fn foreign(&self, file: usize, name: &str) -> bool {
        let Some((root, _)) = name.split_once('.') else { return false };
        let known = |file| self.names.foreign.contains(&(file, root.to_string()));
        !matches!(root, "ESX" | "QBCore") && (known(file) || known(GLOBAL)) && self.names.own(file, name).is_none()
    }

    fn waits(&self, file: usize, body: &[S], speed: &mut Speed, slower: &mut bool) {
        for s in body.iter().filter(|s| !matches!(s, S::Loop(..))) {
            let mut found = Vec::new();
            s.exprs().into_iter().for_each(|e| calls(e, &mut found));
            for c in found.into_iter().filter(|c| is_wait(&self.names.name(file, c))) {
                match c.args.first() {
                    Some(E::Name(n)) => {
                        speed.names.insert(n.to_string());
                    }
                    Some(E::Num(_, ms)) => *slower |= *ms >= speed.tick,
                    _ => {}
                }
            }
            s.blocks().into_iter().for_each(|b| self.waits(file, b, speed, slower));
        }
    }

    fn speeds_up(&self, file: usize, s: &S, speed: &Speed) -> bool {
        let quick = |e: Option<&E>| e.is_none_or(|ms| matches!(ms, E::Num(_, ms) if *ms < speed.tick));
        match s {
            S::Assign(targets, values, _) => targets.iter().zip(values).any(|(t, v)| matches!(t, E::Name(n) if speed.names.contains(&**n)) && quick(Some(v))),
            S::Expr(E::Call(c)) => is_wait(&self.names.name(file, c)) && quick(c.args.first()),
            _ => false,
        }
    }

    fn speeds(&self, file: usize, body: &[S], speed: &Speed, levels: usize) -> bool {
        let inside = |s: &S| levels > 0 && !matches!(s, S::Loop(..)) && s.blocks().into_iter().any(|b| self.speeds(file, b, speed, levels - 1));
        body.iter().any(|s| self.speeds_up(file, s, speed) || inside(s))
    }

    fn hot(&self, file: usize, body: &'a [S], speed: &Speed, fast: bool, levels: usize, out: &mut Vec<&'a Call>) {
        let Some(levels) = levels.checked_sub(1) else { return };
        let fast = fast || body.iter().any(|s| self.speeds_up(file, s, speed));
        for s in body {
            s.exprs().into_iter().for_each(|e| calls(e, out));
            match s {
                S::If(arms, rest, _) => {
                    for (cond, arm) in arms {
                        if !self.once(file, cond, arm, speed) && (self.speeds(file, arm, speed, levels) || (fast && self.near(file, cond))) {
                            self.hot(file, arm, speed, fast, levels, out);
                        }
                    }
                    if let Some(rest) = rest.as_ref().filter(|b| self.speeds(file, b, speed, levels)) {
                        self.hot(file, rest, speed, fast, levels, out);
                    }
                }
                S::For(..) | S::Each(..) | S::Do(_) => s.blocks().into_iter().for_each(|b| self.hot(file, b, speed, fast, levels, out)),
                _ => {}
            }
        }
    }

    fn once(&self, file: usize, cond: &E, arm: &[S], speed: &Speed) -> bool {
        let waits = |s: &S| matches!(s, S::Expr(E::Call(c)) if is_wait(&self.names.name(file, c)) && !self.speeds_up(file, s, speed));
        if arm.iter().any(waits) || matches!(arm.last(), Some(S::Break | S::Goto(_) | S::Return(_))) {
            return true;
        }
        let (mut set, mut once) = (HashSet::new(), false);
        assigned(arm, &mut set);
        cond.each(&mut |e| {
            once |= match e {
                E::Call(c) => self.names.name(file, c).contains("Just"),
                e => spelled(e).is_some_and(|p| set.contains(&p) && !speed.names.contains(&p)),
            }
        });
        once
    }

    fn near(&self, file: usize, cond: &E) -> bool {
        let distance = |e: &E| match e {
            E::Len(_) => true,
            E::Call(c) => self.names.name(file, c).contains("Distance"),
            e => spelled(e).is_some_and(|p| p.to_ascii_lowercase().contains("dist")),
        };
        match cond {
            E::Bin(Op::Lt | Op::Le, a, _) | E::Bin(Op::Gt | Op::Ge, _, a) => distance(a),
            _ => false,
        }
    }

    fn missing(&mut self, file: usize, body: &[S]) {
        for s in body {
            if let S::Each(_, list, turn) = s {
                let mut everyone = false;
                list.iter().for_each(|e| e.each(&mut |e| everyone |= matches!(e, E::Call(c) if self.names.name(file, c) == "GetPlayers")));
                let got = turn.iter().enumerate().find_map(|(i, s)| match s {
                    S::Local(names, values, byte) if let ([n], [E::Call(c)]) = (&names[..], &values[..]) => {
                        let name = self.names.name(file, c);
                        (ends(&name, "GetPlayerFromId") || ends(&name, "Functions.GetPlayer")).then_some((i, n, *byte))
                    }
                    _ => None,
                });
                if let Some((i, n, byte)) = got.filter(|_| everyone)
                    && first_use(&turn[i + 1..], n) == Some(true)
                {
                    self.add("SEC-13", Low, false, (file, byte), "sec13.no_player");
                }
            }
            s.exprs().into_iter().for_each(|e| {
                let mut inner = Vec::new();
                e.each(&mut |e| {
                    if let E::Func(f) = e {
                        inner.push(f.clone());
                    }
                });
                inner.iter().for_each(|f| self.missing(file, &f.body));
            });
            if let S::LocalFunc(_, f) = s {
                self.missing(file, &f.body);
            }
            s.blocks().into_iter().for_each(|b| self.missing(file, b));
        }
    }

    fn growing(&mut self, files: &[(usize, &'a [S])], sent: &HashSet<(usize, usize)>) {
        let tables: HashSet<(usize, String)> = self.names.tables.iter().cloned().collect();
        let mut uses = Uses { names: &self.names, tables: &tables, sent, writes: HashMap::new(), cleared: HashSet::new() };
        files.iter().for_each(|(file, body)| uses.block(*file, body, false));
        let Uses { writes, cleared, .. } = uses;
        let mut open: Vec<_> = writes.into_iter().filter(|(table, _)| !cleared.contains(table)).map(|(_, at)| at).collect();
        open.sort_unstable();
        open.into_iter().for_each(|at| self.add("PERF-07", Info, false, at, "perf07.grows"));
    }
}

fn first_use(body: &[S], n: &str) -> Option<bool> {
    body.iter().find_map(|s| {
        let mut first = None;
        for e in s.exprs() {
            e.each(&mut |e| match e {
                E::Index(base, _) if matches!(&**base, E::Name(m) if **m == *n) => first = first.or(Some(true)),
                E::Call(c) if c.method.is_some() && matches!(&c.callee, E::Name(m) if **m == *n) => first = first.or(Some(true)),
                E::Name(m) if **m == *n => first = first.or(Some(false)),
                _ => {}
            });
        }
        first.or_else(|| s.blocks().into_iter().find_map(|b| first_use(b, n)))
    })
}

struct Speed {
    names: HashSet<String>,
    tick: f64,
}

struct Uses<'u, 'a> {
    names: &'u Names<'a>,
    tables: &'u HashSet<(usize, String)>,
    sent: &'u HashSet<(usize, usize)>,
    writes: HashMap<(usize, String), (usize, usize)>,
    cleared: HashSet<(usize, String)>,
}

impl Uses<'_, '_> {
    fn table(&self, file: usize, e: &E) -> Option<(usize, String)> {
        let key = self.names.key(file, spelled(e)?);
        self.tables.contains(&key).then_some(key)
    }

    fn block(&mut self, file: usize, body: &[S], inside: bool) {
        for s in body {
            if let S::Assign(targets, values, byte) = s {
                for (i, t) in targets.iter().enumerate() {
                    let nil = match values.get(i) {
                        None | Some(E::Nil) => true,
                        Some(E::Bin(Op::Or, _, b)) => matches!(**b, E::Nil),
                        _ => false,
                    };
                    if inside && let Some(table) = self.table(file, t) {
                        self.cleared.insert(table);
                    } else if let E::Index(base, key) = t && let Some(table) = self.table(file, base) {
                        if nil {
                            self.cleared.insert(table);
                        } else if inside && (self.server_id(file, key) || self.sent.contains(&(file, *byte))) {
                            self.writes.entry(table).or_insert((file, *byte));
                        }
                    }
                }
            }
            let read: Vec<&E> = match s {
                S::Assign(_, values, _) => values.iter().collect(),
                S::Each(_, list, _) => list.iter().filter(|e| self.table(file, e).is_none()).collect(),
                _ => s.exprs(),
            };
            read.into_iter().for_each(|e| self.read(file, e));
            if let S::LocalFunc(_, f) = s {
                self.block(file, &f.body, true);
            }
            s.blocks().into_iter().for_each(|b| self.block(file, b, inside));
        }
    }

    fn server_id(&self, file: usize, key: &E) -> bool {
        match key {
            E::Name(n) => matches!(&*self.names.resolved(file, n.to_string()), "source" | "src" | "_source" | "_src"),
            E::Index(_, field) => matches!(&**field, E::Str(f) if &**f == "source"),
            E::Call(c) => c.method.is_none() && matches!(&c.callee, E::Name(n) if &**n == "tostring") && c.args.first().is_some_and(|a| self.server_id(file, a)),
            _ => false,
        }
    }

    fn read(&mut self, file: usize, e: &E) {
        if let Some(table) = self.table(file, e) {
            self.cleared.insert(table);
            return;
        }
        match e {
            E::Index(base, key) => {
                if self.table(file, base).is_none() {
                    self.read(file, base);
                }
                self.read(file, key);
            }
            E::Len(list) if self.table(file, list).is_some() => {}
            E::Call(c) => {
                let name = self.names.name(file, c);
                let reads = matches!(&*name, "pairs" | "ipairs" | "next" | "json.encode" | "print" | "cb" | "TriggerClientEvent" | "TriggerLatentClientEvent" | "table.insert");
                self.read(file, &c.callee);
                for a in &c.args {
                    if !reads || self.table(file, a).is_none() {
                        self.read(file, a);
                    }
                }
            }
            E::Func(f) => self.block(file, &f.body, true),
            E::Bin(_, a, b) => {
                self.read(file, a);
                self.read(file, b);
            }
            E::Not(a) | E::Neg(a) | E::Len(a) => self.read(file, a),
            E::Table(fields) => fields.iter().for_each(|(k, v)| {
                k.iter().for_each(|k| self.read(file, k));
                self.read(file, v);
            }),
            _ => {}
        }
    }
}
