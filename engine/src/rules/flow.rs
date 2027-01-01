use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::ir::{Call, E, Func, Name, Op, S};
use super::sec04::{self, RUNS};
use super::sinks::{self, deal};
use super::sql;

pub type Path = Rc<str>;
pub type Paths = BTreeMap<Path, u16>;

pub const LOW: u16 = 1;
pub const HIGH: u16 = 2;
pub const LISTED: u16 = 4;
pub const FUNDED: u16 = 8;
pub const OWNED: u16 = 16;
pub const CHECKED: u16 = 32;
pub const SEEN: u16 = 64;
pub const NUMBER: u16 = 128;

pub const PLAIN: u16 = 256;
pub const PARTLY: u16 = 512;
pub const SCALED: u16 = 1024;
const OURS: u16 = 2048;
const HELD: u16 = 4096;

pub const PERM: u16 = 1;
pub const NEAR: u16 = 2;
pub const STATE: u16 = 4;
pub const TIME: u16 = 8;
pub const FUNDS: u16 = 16;
pub const RECORD: u16 = 32;
pub const ASKED: u16 = 64;
pub const TAKEN: u16 = 128;

pub const MINE: u16 = 256;
pub const JOB: u16 = 512;
pub const GRADE: u16 = 1024;
pub const ABSENT: u16 = 2048;
pub const LOCK: u16 = 4096;

const DEPTH: usize = 24;
const STEPS: usize = 60_000;
const TOTAL: usize = 20_000_000;
const PATIENCE: Duration = Duration::from_secs(20);
const KEPT: usize = 300_000;
const TEXT: usize = 4096;
const CHOICES: usize = 24;
const FIELDS: usize = 8;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    dead: bool,
    pub sender: u16,
    pub paths: Paths,
    pub funds_at: usize,
    pub state_at: usize,
}

impl Facts {
    fn and(mut self, other: &Facts) -> Facts {
        self.dead |= other.dead;
        self.sender |= other.sender;
        self.funds_at = self.funds_at.max(other.funds_at);
        self.state_at = self.state_at.max(other.state_at);
        for (p, bits) in &other.paths {
            *self.paths.entry(p.clone()).or_default() |= bits;
        }
        self
    }

    fn or(self, other: &Facts) -> Facts {
        if self.dead {
            return other.clone();
        }
        if other.dead {
            return self;
        }
        let paths = self.paths.iter().filter_map(|(p, a)| Some((p.clone(), a & other.paths.get(p)?))).filter(|(_, b)| *b != 0).collect();
        Facts { dead: false, sender: self.sender & other.sender, paths, funds_at: self.funds_at.min(other.funds_at), state_at: self.state_at.min(other.state_at) }
    }

    fn dead() -> Facts {
        Facts { dead: true, ..Facts::default() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Who {
    Own,
    Target(Paths),
    Sent(Paths),
    Other,
}

#[derive(Clone, Debug, Default)]
pub enum What {
    #[default]
    Some,
    Nil,
    Bool(bool),
    Num(f64),
    Str(Name),
    Id(Who),
    Ident(Who),
    Player(Who, Name),
    Ped(Who),
    Pos(Who),
    Dist(Who, Who),
    Ext(Name),
    Func(Rc<Func>, Env, usize),
    Table(Rc<RefCell<Table>>),
    Reply,
    Bag(Who),
    PlayerName,
    Type(Paths),
    /// Whether this condition holds on the side that is walked.
    Here(bool),
}

#[derive(Debug, Default)]
pub struct Table {
    fields: BTreeMap<Name, V>,
    any: Option<V>,
    open: bool,
    fresh: bool,
    people: bool,
}

#[derive(Clone, Debug, Default)]
pub struct V {
    pub what: What,
    pub client: Paths,
    pub keys: Paths,
    tells: u16,
    when: Option<Rc<(Facts, Facts)>>,
    pub db: Option<Rc<sql::Query>>,
    pub glued: bool,
    pub kept: bool,
    holds: u8,
    like: Option<Name>,
    either: bool,
    /// The value is one of its client paths, not a mix such as a sum: a limit on it limits each of them.
    picked: bool,
    more: Option<Rc<Vec<V>>>,
    also: Vec<V>,
}

impl V {
    pub fn of(what: What) -> V {
        V { what, ..V::default() }
    }

    fn tells(bits: u16) -> V {
        V { tells: bits, ..V::default() }
    }

    fn ext(name: &str) -> V {
        V::of(What::Ext(name.into()))
    }

    pub fn str(&self) -> Option<&str> {
        match &self.what {
            What::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn text(&self) -> Name {
        match &self.what {
            What::Str(s) => s.clone(),
            What::Num(n) => n.to_string().into(),
            _ => self.like.clone().unwrap_or_else(|| sec04::GAP.into()),
        }
    }

    fn holds(&self) -> u8 {
        self.holds | if matches!(self.what, What::Ident(_)) { sec04::PEOPLE } else { 0 }
    }

    pub fn carries(&self) -> u8 {
        let mut bits = 0;
        self.any(&mut |v| {
            bits |= v.holds();
            false
        });
        bits
    }

    fn key(&self) -> Option<Name> {
        match &self.what {
            What::Str(s) => Some(s.clone()),
            What::Num(n) if n.fract() == 0.0 && n.abs() < 1e9 => Some((*n as i64).to_string().into()),
            _ => None,
        }
    }

    pub fn is_own(&self) -> bool {
        matches!(&self.what, What::Id(Who::Own) | What::Ident(Who::Own) | What::Player(Who::Own, _) | What::Ped(Who::Own))
    }

    pub fn who(&self) -> Who {
        match &self.what {
            What::Id(w) | What::Ident(w) | What::Player(w, _) | What::Ped(w) | What::Pos(w) => w.clone(),
            _ if !self.client.is_empty() => Who::Target(self.client.clone()),
            _ if !self.keys.is_empty() => Who::Target(self.keys.clone()),
            _ => Who::Other,
        }
    }

    pub fn field(&self, name: &str) -> Option<V> {
        self.read().filter_map(|t| t.borrow().fields.get(name).cloned()).reduce(V::shallow_or)
    }

    fn tables(&self) -> impl Iterator<Item = &Rc<RefCell<Table>>> {
        std::iter::once(self).chain(&self.also).filter_map(|v| if let What::Table(t) = &v.what { Some(t) } else { None })
    }

    fn read(&self) -> impl Iterator<Item = &Rc<RefCell<Table>>> {
        self.tables().take(if self.either { CHOICES } else { 1 })
    }

    pub fn values(&self) -> Vec<V> {
        self.read().flat_map(|t| t.borrow().fields.values().chain(&t.borrow().any).cloned().collect::<Vec<_>>()).collect()
    }

    pub fn deep(&self) -> Paths {
        let mut out = Paths::new();
        self.any(&mut |v| {
            merge(&mut out, &v.client);
            false
        });
        out
    }

    pub fn any(&self, test: &mut dyn FnMut(&V) -> bool) -> bool {
        fn walk(v: &V, depth: usize, left: &mut usize, test: &mut dyn FnMut(&V) -> bool) -> bool {
            *left = left.saturating_sub(1);
            test(v) || (depth > 0 && *left > 0 && v.values().iter().any(|v| walk(v, depth - 1, left, test)))
        }
        walk(self, 3, &mut 20_000, test)
    }

    pub fn has(&self, names: &[&str]) -> bool {
        self.read().any(|t| names.iter().any(|n| t.borrow().fields.contains_key(*n)) || (names.is_empty() && t.borrow().people))
    }

    fn is_remote(&self) -> bool {
        matches!(&self.what, What::Ext(n) if n.starts_with(REMOTE))
    }

    pub fn falsy(&self) -> bool {
        matches!(self.what, What::Nil | What::Bool(false))
    }

    pub fn grown(&self) -> bool {
        self.tables().any(|t| t.try_borrow().is_ok_and(|t| !t.fresh && t.any.is_some()))
    }

    fn plain(&self) -> bool {
        matches!(self.what, What::Some | What::Nil | What::Bool(_) | What::Num(_) | What::Str(_))
    }

    fn or(mut self, mut other: V) -> V {
        let more = match (self.more.take(), other.more.take()) {
            (Some(a), Some(b)) => {
                let at = |v: &Vec<V>, i: usize| v.get(i).cloned().unwrap_or(V::of(What::Nil));
                Some(Rc::new((0..a.len().max(b.len())).map(|i| at(&a, i).shallow_or(at(&b, i))).collect()))
            }
            (a, b) => a.or(b),
        };
        let when = (self.when.is_some() || other.when.is_some() || matches!((&self.what, &other.what), (What::Bool(_) | What::Nil, What::Bool(_) | What::Nil)))
            .then(|| Rc::new((holds(&self, true).or(&holds(&other, true)), holds(&self, false).or(&holds(&other, false)))));
        let mut also = std::mem::take(&mut self.also);
        if let (What::Func(f, ..), What::Func(g, ..)) = (&self.what, &other.what)
            && !Rc::ptr_eq(f, g)
            && also.len() < CHOICES
        {
            also.push(V::of(other.what.clone()));
        }
        let mut either = self.either || other.either || matches!((&self.what, &other.what), (What::Str(a), What::Str(b)) if a != b) || matches!((&self.what, &other.what), (What::Str(_), What::Some) | (What::Some, What::Str(_)));
        if let (What::Table(_), What::Table(b)) = (&self.what, &other.what)
            && also.len() < CHOICES
            && !self.tables().chain(also.iter().flat_map(V::tables)).any(|t| Rc::ptr_eq(t, b))
        {
            also.push(V::of(other.what.clone()));
            either = true;
        }
        also.append(&mut other.also);
        also.truncate(CHOICES);
        let mut client = self.client.clone();
        for (p, bits) in &other.client {
            client.entry(p.clone()).and_modify(|b| *b &= bits).or_insert(*bits);
        }
        let mut keys = self.keys.clone();
        merge(&mut keys, &other.keys);
        let truth = |w: &What| match w {
            What::Bool(b) => Some(*b),
            What::Nil => Some(false),
            _ => None,
        };
        let (a, b) = (truth(&self.what), truth(&other.what));
        let mut what = if self.falsy() || (self.plain() && !other.plain()) || matches!(self.what, What::Some) { other.what } else { self.what };
        if a != b && truth(&what).is_some() {
            what = What::Some;
        }
        let like = self.like.filter(|l| other.like.as_ref() == Some(l));
        let holds = self.holds | other.holds;
        let picked = (self.client.len() < 2 || self.picked) && (other.client.len() < 2 || other.picked);
        V { what, client, keys, tells: self.tells | other.tells, when, db: self.db.or(other.db), glued: self.glued || other.glued, kept: self.kept || other.kept, holds, like, either, picked, more, also }
    }

    fn among(self, v: V) -> V {
        let other = |v: &V| v.client.is_empty() && matches!(v.what, What::Some | What::Id(Who::Other));
        match (self.is_own(), v.is_own()) {
            (false, true) if other(&self) => self,
            (true, false) if other(&v) => v,
            _ => self.shallow_or(v),
        }
    }

    fn shallow_or(mut self, other: V) -> V {
        if matches!((&self.what, &other.what), (What::Table(_), What::Table(_))) {
            merge(&mut self.client, &other.client);
            self.either = false;
            for t in other.tables() {
                if self.also.len() < CHOICES && !self.tables().any(|have| Rc::ptr_eq(have, t)) {
                    self.also.push(V::of(What::Table(t.clone())));
                }
            }
            return self;
        }
        self.or(other)
    }
}

fn merge(into: &mut Paths, from: &Paths) {
    for (p, bits) in from {
        *into.entry(p.clone()).or_default() |= bits;
    }
}

fn partly(mut facts: Facts, paths: &Paths) -> Facts {
    if !facts.dead {
        merge(&mut facts.paths, paths);
    }
    facts
}

fn listed(paths: &Paths) -> Paths {
    paths.keys().map(|p| (p.clone(), LISTED)).collect()
}

fn holds(v: &V, truth: bool) -> Facts {
    if matches!((&v.what, truth), (What::Nil | What::Bool(false), true) | (What::Bool(true), false)) {
        return Facts::dead();
    }
    let mut facts = v.when.as_ref().map(|w| if truth { w.0.clone() } else { w.1.clone() }).unwrap_or_default();
    if truth {
        // `getInventoryItem(name)` exists for every item; only a comparison says the player has some.
        facts.sender |= v.tells & !FUNDS;
        merge(&mut facts.paths, &v.keys);
        if let Some(q) = &v.db {
            facts = facts.and(&found(q));
        }
    } else {
        facts.sender |= v.tells & (STATE | TIME) | absent(v) | if v.tells & STATE != 0 { LOCK } else { 0 };
        if let (What::Ident(Who::Other), Some(q)) = (&v.what, &v.db) {
            let named = q.columns.iter().filter(|c| c.filter).flat_map(|c| c.value.client.keys());
            facts.paths.extend(named.map(|p| (p.clone(), LISTED | OWNED)));
        }
    }
    facts
}

fn absent(v: &V) -> u16 {
    if v.db.as_ref().is_some_and(|q| q.verb == "SELECT") { ABSENT } else { 0 }
}

fn found(q: &sql::Query) -> Facts {
    let mut facts = Facts { sender: if q.once() { RECORD } else { 0 }, ..Facts::default() };
    let bits = if q.own { LISTED | OWNED } else { LISTED };
    for c in q.columns.iter().filter(|c| c.filter) {
        for p in c.value.client.keys() {
            facts.paths.insert(p.clone(), bits);
        }
    }
    facts
}

#[derive(Debug, Default)]
pub struct Scope {
    names: RefCell<BTreeMap<Name, (V, usize)>>,
    up: Option<Env>,
}
pub type Env = Rc<Scope>;

impl Scope {
    fn new(up: Option<Env>) -> Env {
        Rc::new(Scope { names: RefCell::default(), up })
    }

    fn holder(self: &Env, name: &str) -> Option<Env> {
        let mut at = Some(self.clone());
        while let Some(scope) = at {
            if scope.names.borrow().contains_key(name) {
                return Some(scope);
            }
            at = scope.up.clone();
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Event,
    Callback,
    Command,
    Admin,
    Item,
    Http,
    Nui,
}

#[derive(Debug)]
pub struct Entry {
    pub kind: Kind,
    pub name: Name,
    pub file: usize,
    pub byte: usize,
    pub params: Vec<Name>,
    pub sites: Vec<Site>,
    pub off: bool,
    /// Its own client paths start with this number and `#`.
    pub id: usize,
    arms: Vec<Arm>,
    handler: V,
}

#[derive(Debug)]
pub struct Site {
    pub file: usize,
    pub byte: usize,
    pub name: Name,
    pub player: Option<Who>,
    pub args: Vec<V>,
    pub facts: Facts,
    pub waits: usize,
    pub query: Option<Rc<sql::Query>>,
    pub known: bool,
    pub inner: bool,
    pub turns: Paths,
    pub calls: Vec<(usize, usize)>,
}

impl Site {
    pub fn method(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or_default()
    }

    pub fn known(&self, path: &str, frozen: u16) -> u16 {
        frozen | self.facts.paths.get(path).copied().unwrap_or(0)
    }
}

pub struct Flow {
    pub backdoors: BTreeMap<(usize, usize), sec04::Hit>,
    pub entries: Vec<Entry>,
    pub cut: Option<(usize, usize)>,
    tables: Vec<Rc<RefCell<Table>>>,
}

impl Drop for Flow {
    fn drop(&mut self) {
        for t in &self.tables {
            let old = std::mem::take(&mut *t.borrow_mut());
            drop(old);
        }
    }
}

pub fn walk<'a>(name: &'a str, client: Option<bool>, files: Vec<(usize, &'a str, &'a [S])>) -> Flow {
    let globals = Scope::new(None);
    let mut w = Walker { resource: name, client, files, globals: globals.clone(), captured: vec![globals], own: format!("exports.{name}."), since: Some(Instant::now()), base: depth(), ..Walker::default() };
    for at in 0..w.files.len() {
        w.module(at);
    }
    let wanted = |(e, _): &(Entry, bool)| if client == Some(true) { matches!(e.kind, Kind::Command | Kind::Nui) } else { e.kind != Kind::Nui };
    w.entries.retain(wanted);
    for round in 0..2 {
        let mut i = 0;
        while i < w.entries.len() {
            w.run(i, round == 1);
            i += 1;
        }
    }
    let known = w.entries.len();
    w.unreached();
    let found = w.entries.split_off(known);
    w.entries.extend(found.into_iter().filter(wanted));
    let mut i = known;
    while i < w.entries.len() {
        w.run(i, true);
        i += 1;
    }
    let net = std::mem::take(&mut w.net);
    let entries = std::mem::take(&mut w.entries).into_iter().filter(|(e, wait)| {
        let apart = |arms: &[Arm]| arms.iter().any(|a| e.arms.iter().any(|b| (a.0, a.1) == (b.0, b.1) && a.2 != b.2));
        !wait || net.iter().any(|(n, arms)| *n == e.name && !apart(arms))
    });
    let entries = entries.map(|(e, _)| e).collect();
    for scope in &w.captured {
        scope.names.borrow_mut().clear();
    }
    Flow { entries, cut: w.cut, backdoors: std::mem::take(&mut w.backdoors), tables: std::mem::take(&mut w.tables) }
}

#[derive(Default)]
struct Walker<'a> {
    resource: &'a str,
    client: Option<bool>,
    files: Vec<(usize, &'a str, &'a [S])>,
    modules: BTreeMap<usize, V>,
    globals: Env,
    captured: Vec<Env>,
    made: Vec<V>,
    seen: BTreeSet<*const Func>,
    entered: BTreeSet<*const Func>,
    entries: Vec<(Entry, bool)>,
    net: Vec<(Name, Vec<Arm>)>,
    arms: Vec<Arm>,
    own: String,
    exports: BTreeMap<Name, V>,
    sites: Vec<Site>,
    record: bool,
    running: bool,
    file: usize,
    at: usize,
    facts: Facts,
    source: V,
    entry: usize,
    waits: usize,
    conds: usize,
    off: usize,
    held: Vec<Vec<(Env, Name, V)>>,
    jumps: BTreeMap<Name, (Facts, usize)>,
    broke: usize,
    turns: Paths,
    stack: Vec<*const Func>,
    calls: Vec<(usize, usize)>,
    returns: Vec<Vec<(V, Facts)>>,
    waited: usize,
    steps: usize,
    total: usize,
    since: Option<Instant>,
    base: usize,
    tables: Vec<Rc<RefCell<Table>>>,
    stored: usize,
    cut: Option<(usize, usize)>,
    backdoors: BTreeMap<(usize, usize), sec04::Hit>,
}

type Arm = (usize, usize, usize);

type Falls = bool;

#[inline(never)]
fn depth() -> usize {
    let here = 0u8;
    std::hint::black_box(&here) as *const u8 as usize
}

impl Walker<'_> {
    fn scope(&mut self, up: &Env) -> Env {
        Scope::new(Some(up.clone()))
    }

    fn module(&mut self, at: usize) -> V {
        let (file, _, body) = self.files[at];
        if let Some(v) = self.modules.get(&file) {
            return v.clone();
        }
        self.modules.insert(file, V::default());
        let (caller, steps, conds) = ((self.file, self.at), std::mem::take(&mut self.steps), std::mem::take(&mut self.conds));
        let facts = std::mem::take(&mut self.facts);
        self.file = file;
        self.returns.push(Vec::new());
        let env = self.scope(&self.globals.clone());
        self.block(body, &env);
        let v = self.returns.pop().into_iter().flatten().map(|(v, _)| v).reduce(V::or).unwrap_or_default();
        ((self.file, self.at), self.steps, self.conds, self.facts) = (caller, steps, conds, facts);
        self.modules.insert(file, v.clone());
        v
    }

    fn run(&mut self, i: usize, record: bool) {
        let (kind, handler, params) = (self.entries[i].0.kind, self.entries[i].0.handler.clone(), self.entries[i].0.params.len());
        (self.record, self.running) = (record, true);
        self.entries[i].0.id = i;
        (self.entry, self.steps, self.waits, self.conds) = (i, 0, 0, 0);
        self.facts = Facts { sender: if kind == Kind::Admin { PERM } else { 0 }, ..Facts::default() };
        let own = V::of(What::Id(Who::Own));
        let sent = |n: usize| V { client: Paths::from([(format!("{i}#{n}").into(), 0)]), ..V::default() };
        self.source = if kind == Kind::Event { own.clone() } else { V::default() };
        let rest = if self.entries[i].0.params.last().is_some_and(|p| **p == *"...") { 7 } else { 0 };
        let args = (0..params.max(1) + rest).map(|n| match (kind, n) {
            (Kind::Callback, 1) if self.replies(i) => V::of(What::Reply),
            (Kind::Event, _) | (Kind::Http, 0) => sent(n),
            (Kind::Http, _) => V::default(),
            (Kind::Nui, 0) => sent(0),
            (Kind::Nui, _) => V::default(),
            (_, 0) if self.entries[i].0.name.starts_with("esx:") => V::of(What::Player(Who::Own, "".into())),
            (_, 0) => own.clone(),
            (Kind::Item, _) => V::default(),
            _ => sent(n),
        });
        let args = args.collect();
        (self.file, self.at) = (self.entries[i].0.file, self.entries[i].0.byte);
        let answer = self.call(&handler, args);
        if kind == Kind::Callback && !self.replies(i) {
            self.site("#reply".into(), None, vec![answer], self.at, None);
        }
        let sites = std::mem::take(&mut self.sites);
        if record {
            self.entries[i].0.sites = sites;
        }
        self.source = V::default();
    }

    fn unreached(&mut self) {
        let mut i = 0;
        while let Some(f) = self.made.get(i).cloned() {
            i += 1;
            let What::Func(func, ..) = &f.what else { continue };
            if self.entered.contains(&Rc::as_ptr(func)) {
                continue;
            }
            (self.entry, self.steps, self.waits, self.conds, self.facts, self.record) = (self.entries.len(), 0, 0, 0, Facts::default(), false);
            let args = vec![V::default(); func.params.len()];
            self.call(&f, args);
        }
    }

    /// ESX and QBCore pass the reply function second, ox_lib returns the answer.
    fn replies(&self, i: usize) -> bool {
        !self.entries[i].0.name.starts_with("ox:")
    }

    fn step(&mut self) -> bool {
        self.steps += 1;
        self.total += 1;
        if self.total.is_multiple_of(256) && self.since.is_some_and(|s| s.elapsed() > PATIENCE) {
            self.total = TOTAL;
        }
        let goes = self.steps <= STEPS && self.total < TOTAL && depth().abs_diff(self.base) < crate::PARSE_STACK / 2;
        if !goes {
            self.cut();
        }
        goes
    }

    fn cut(&mut self) {
        let entry = self.entries.get(self.entry).filter(|_| self.running);
        let at = entry.map_or((self.file, self.at), |(e, _)| (e.file, e.byte));
        self.cut.get_or_insert(at);
    }

    fn keep(&mut self) {
        self.stored += 1;
        if self.stored > KEPT {
            self.total = TOTAL;
        }
    }

    fn table(&mut self, t: Table) -> V {
        self.keep();
        let t = Rc::new(RefCell::new(t));
        self.tables.push(t.clone());
        V::of(What::Table(t))
    }

    fn block(&mut self, body: &[S], env: &Env) -> Falls {
        let mut falls = true;
        for s in body {
            match s {
                S::Label(n) => {
                    if let Some((jumped, waits)) = self.jumps.remove(n) {
                        self.waits = self.waits.max(waits);
                        self.facts = if falls { std::mem::take(&mut self.facts).or(&jumped) } else { jumped };
                        falls = true;
                    }
                }
                _ => falls = falls && self.statement(s, env),
            }
        }
        falls
    }

    fn branch(&mut self, body: &[S], env: &Env, facts: Facts) -> (Falls, Facts) {
        let before = std::mem::replace(&mut self.facts, facts);
        self.open();
        let off = usize::from(self.facts.dead);
        self.off += off;
        let scope = self.scope(env);
        self.facts.dead = false;
        let waits = self.waits;
        let falls = self.block(body, &scope);
        if !falls {
            self.waits = waits;
        }
        self.close();
        self.off -= off;
        (falls, std::mem::replace(&mut self.facts, before))
    }

    fn open(&mut self) {
        self.conds += 1;
        self.held.push(Vec::new());
    }

    fn close(&mut self) {
        self.conds -= 1;
        for (scope, n, old) in self.held.pop().unwrap_or_default() {
            self.hold(&scope, &n, &old);
            if let Some((v, _)) = scope.names.borrow_mut().get_mut(&n) {
                *v = old.or(std::mem::take(v));
            }
        }
    }

    fn hold(&mut self, scope: &Env, n: &Name, old: &V) {
        let declared = scope.names.borrow().get(n).map_or(0, |(_, conds)| *conds);
        if self.conds > declared
            && let Some(held) = self.held.last_mut()
            && !held.iter().any(|(s, m, _)| Rc::ptr_eq(s, scope) && m == n)
        {
            held.push((scope.clone(), n.clone(), old.clone()));
        }
    }

    fn statement(&mut self, s: &S, env: &Env) -> Falls {
        if !self.step() {
            return false;
        }
        match s {
            S::Local(names, values, byte) => {
                self.at = *byte;
                let values = self.list(values, names.len(), env);
                for (n, v) in names.iter().zip(values) {
                    let v = self.noted(v);
                    env.names.borrow_mut().insert(n.clone(), (v, self.conds));
                }
            }
            S::LocalFunc(name, f) => {
                let v = self.function(f, env);
                env.names.borrow_mut().insert(name.clone(), (v, self.conds));
            }
            S::Assign(targets, values, byte) => {
                self.at = *byte;
                let values = self.list(values, targets.len(), env);
                self.at = *byte;
                for (t, v) in targets.iter().zip(values) {
                    let v = self.noted(v);
                    self.assign(t, v, env);
                }
            }
            S::Expr(e) => {
                self.eval(e, env);
                return !matches!(e, E::Call(c) if matches!(&c.callee, E::Name(n) if **n == *"error"));
            }
            S::If(branches, other, byte) => {
                self.at = *byte;
                return self.branches(branches, other.as_deref(), env);
            }
            S::Loop(cond, body, until) => {
                let known = match cond {
                    Some(c) => {
                        let v = self.eval(c, env);
                        self.facts.clone().and(&holds(&v, true))
                    }
                    None => self.facts.clone(),
                };
                let scope = self.scope(env);
                let (_, after) = self.branch(body, &scope, known);
                if let Some(until) = until {
                    self.eval(until, &scope);
                }
                if cond.is_none() {
                    self.facts = after;
                }
            }
            S::For(name, from, to, body, byte) => {
                self.at = *byte;
                self.eval(from, env);
                let to = self.eval(to, env);
                let unbounded: Paths = to.client.iter().filter(|(p, bits)| self.known(p, **bits) & (HIGH | LISTED | FUNDED) == 0).map(|(p, b)| (p.clone(), *b)).collect();
                let turns = std::mem::replace(&mut self.turns, unbounded);
                let scope = self.scope(env);
                scope.names.borrow_mut().insert(name.clone(), (V::default(), self.conds));
                let end = self.branch(body, &scope, self.facts.clone());
                self.turns = turns;
                if !matches!(to.what, What::Num(_)) {
                    self.every(body, end, to.client.is_empty());
                }
            }
            S::Each(names, list, body) => self.each(names, list, body, env),
            S::Do(body) => {
                let scope = self.scope(env);
                return self.block(body, &scope);
            }
            S::Return(values) => {
                let mut values: Vec<V> = values.iter().map(|e| self.eval(e, env)).collect();
                let mut v = if values.is_empty() { V::of(What::Nil) } else { values.remove(0) };
                if !values.is_empty() {
                    v.more = Some(Rc::new(values));
                }
                let facts = self.facts.clone();
                if let Some(r) = self.returns.last_mut() {
                    r.push((v, facts));
                }
                self.waited = self.waited.max(self.waits);
                return false;
            }
            S::Break => {
                self.broke = self.broke.max(self.waits);
                return false;
            }
            S::Goto(n) => {
                let jump = match self.jumps.remove(n) {
                    Some((other, waits)) => (other.or(&self.facts), waits.max(self.waits)),
                    None => (self.facts.clone(), self.waits),
                };
                self.jumps.insert(n.clone(), jump);
                return false;
            }
            S::Label(_) => {}
        }
        if matches!(s, S::Loop(..) | S::For(..) | S::Each(..)) {
            self.waits = self.waits.max(std::mem::take(&mut self.broke));
        }
        true
    }

    fn noted(&self, v: V) -> V {
        if self.conds == 0 || v.falsy() {
            return v;
        }
        V { when: Some(Rc::new((self.facts.clone().and(&holds(&v, true)), holds(&v, false)))), ..v }
    }

    fn branches(&mut self, branches: &[(E, Vec<S>)], other: Option<&[S]>, env: &Env) -> Falls {
        let (start, at) = (self.facts.clone(), self.at);
        let mut ends: Vec<Facts> = Vec::new();
        let (mut rest, mut decided) = (start.clone(), false);
        for (n, (cond, body)) in branches.iter().enumerate() {
            self.arms.push((self.file, at, n));
            self.facts = rest.clone();
            let v = self.eval(cond, env);
            let tested = self.facts.clone();
            if let What::Here(here) = v.what {
                self.arms.pop();
                rest = tested;
                if !here {
                    continue;
                }
                let (falls, end) = self.branch(body, env, rest.clone());
                ends.extend(falls.then_some(end));
                decided = true;
                break;
            }
            let clamped = self.clamped(body, env);

            let (falls, end) = self.branch(body, env, tested.clone().and(&self.dated(holds(&v, true))));
            self.arms.pop();
            rest = tested.and(&self.dated(holds(&v, false)));
            if falls {
                let mut end = end;
                for p in clamped {
                    if let Some(bits) = rest.paths.get(&p) {
                        *end.paths.entry(p).or_default() |= bits;
                    }
                }
                ends.push(end);
            }
        }
        match other {
            _ if decided => {}
            Some(body) => {
                self.arms.push((self.file, at, branches.len()));
                let (falls, end) = self.branch(body, env, rest);
                self.arms.pop();
                if falls {
                    ends.push(end);
                }
            }
            None => ends.push(rest),
        }
        let Some(first) = ends.pop() else {
            self.facts = start;
            return false;
        };
        self.facts = ends.iter().fold(first, |a, b| a.or(b));
        self.facts.dead = false;
        true
    }

    fn dated(&self, mut facts: Facts) -> Facts {
        if facts.sender & STATE != 0 && facts.state_at == 0 {
            facts.state_at = self.waits;
        }
        facts
    }

    fn clamped(&self, body: &[S], env: &Env) -> Vec<Path> {
        let mut out = Vec::new();
        for s in body {
            if let S::Assign(targets, values, _) = s
                && let ([E::Name(n)], [E::Num(..) | E::Index(..) | E::Name(_)]) = (&targets[..], &values[..])
                && let Some(scope) = env.holder(n)
                && let Some((v, _)) = scope.names.borrow().get(n)
            {
                out.extend(v.client.keys().cloned());
            }
        }
        out
    }

    fn each(&mut self, names: &[Name], list: &[E], body: &[S], env: &Env) {
        let table = match list {
            [E::Call(c)] if matches!(&c.callee, E::Name(n) if matches!(&**n, "pairs" | "ipairs" | "each" | "lib.each")) => c.args.first(),
            [E::Name(next), t, ..] if **next == *"next" => Some(t),
            _ => None,
        };
        let list = match table {
            Some(t) => self.eval(t, env),
            None => {
                let v = list.iter().map(|e| self.eval(e, env)).fold(V::default(), V::or);
                V { what: What::Some, ..v }
            }
        };
        let (key, value) = self.element(&list);
        let scope = self.scope(env);
        for (i, n) in names.iter().enumerate() {
            let v = if i == 0 { key.clone() } else { value.clone() };
            scope.names.borrow_mut().insert(n.clone(), (v, self.conds));
        }
        let end = self.branch(body, &scope, self.facts.clone());
        self.every(body, end, list.client.is_empty());
    }

    fn every(&mut self, body: &[S], (falls, after): (Falls, Facts), ours: bool) {
        if falls && !leaves_loop(body) {
            if ours && after.sender & (TAKEN | FUNDS) != 0 {
                self.facts.sender |= after.sender & (TAKEN | FUNDS);
                self.facts.funds_at = after.funds_at;
            }
            for (p, bits) in after.paths.into_iter().filter(|(p, _)| p.contains(".*")) {
                *self.facts.paths.entry(p).or_default() |= bits;
            }
        }
    }

    fn element(&mut self, list: &V) -> (V, V) {
        let mut value = V { client: children(&list.client, "*"), db: list.db.clone(), tells: list.tells, kept: list.kept, holds: list.holds(), ..V::default() };
        let key = V { client: children(&list.client, "*"), ..V::default() };
        for t in list.read() {
            let t = t.borrow();
            self.total += t.fields.len();
            for v in t.fields.values().chain(&t.any) {
                value = value.or(v.clone());
            }
            value.kept |= !t.fresh || list.kept;
            value.either = false;
            let mut likes = t.fields.values().chain(&t.any).map(|v| v.like.as_ref());
            value.like = likes.next().flatten().filter(|l| likes.all(|other| other == Some(l))).cloned();
        }
        (key, value)
    }

    fn assign(&mut self, target: &E, v: V, env: &Env) {
        match target {
            E::Name(n) => {
                let scope = env.holder(n).unwrap_or_else(|| self.globals.clone());
                let old = scope.names.borrow().get(n).cloned();
                if let Some((old, _)) = &old {
                    self.hold(&scope, n, old);
                }
                scope.names.borrow_mut().insert(n.clone(), (v, old.map_or(0, |(_, conds)| conds)));
            }
            E::Index(base, key) => {
                let (base, key) = (self.eval(base, env), self.eval(key, env));
                if let What::Bag(who) = &base.what {
                    self.site("#bag".into(), Some(who.clone()), vec![key, v, V::of(What::Bool(true))], self.at, None);
                    return;
                }
                if matches!(&base.what, What::Ext(n) if **n == *"exports") && let Some(k) = key.key() {
                    self.exports.insert(k, v);
                    return;
                }
                self.site_index(&base, &key, &v);
                let v = self.frozen(v);
                if let (Some(_), Some(k)) = (single(&base.client), key.key()) {
                    let bits = v.deep().iter().fold(u16::MAX, |all, (p, b)| all & self.known(p, *b));
                    for p in children(&base.client, &k).into_keys() {
                        self.remember(env, &p);
                        self.facts.paths.insert(p, bits);
                    }
                }
                for t in base.tables() {
                    let (mut t, v) = (t.borrow_mut(), v.clone());
                    match key.key() {
                        Some(k) => {
                            let old = t.fields.remove(&k).filter(|_| self.conds > 0 || !base.also.is_empty());
                            let v = if let Some(old) = old { old.shallow_or(v) } else { v };
                            t.fields.insert(k, v);
                        }
                        None if v.falsy() => {}
                        None => {
                            t.people |= matches!(key.what, What::Ident(_));
                            t.open |= !key.client.is_empty();
                            t.any = Some(if let Some(old) = t.any.take() { old.among(v) } else { v });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn remember(&self, env: &Env, path: &Path) {
        let (known, mut at) = (self.known(path, 0), Some(env.clone()));
        while let Some(scope) = at {
            scope.names.borrow_mut().values_mut().filter_map(|(v, _)| v.client.get_mut(path)).for_each(|bits| *bits |= known);
            at = scope.up.clone();
        }
    }

    fn site_index(&mut self, base: &V, key: &V, v: &V) {
        if !self.record || !base.client.is_empty() {
            return;
        }
        let kept = match &base.what {
            What::Table(t) => !t.borrow().fresh,
            _ => base.kept,
        };
        if !key.client.is_empty() || (key.is_own() && v.falsy()) {
            self.site("[]".into(), None, vec![key.clone(), v.clone()], self.at, None);
        } else if kept && !v.deep().is_empty() && key.str().is_some() {
            self.site("#store".into(), None, vec![key.clone(), v.clone()], self.at, None);
        }
    }

    fn frozen(&self, mut v: V) -> V {
        let trusted = if self.facts.sender & (PERM | JOB) == PERM { LISTED | LOW | HIGH } else { 0 };
        self.freeze(&mut v, trusted, 3);
        v
    }

    fn freeze(&self, v: &mut V, trusted: u16, depth: usize) {
        if let (What::Table(t), true) = (&v.what, depth > 0)
            && let Ok(mut t) = t.try_borrow_mut()
        {
            t.fields.values_mut().for_each(|v| self.freeze(v, trusted, depth - 1));
        }
        for (p, bits) in v.client.iter_mut() {
            *bits = self.known(p, *bits) | trusted;
            if self.facts.sender & FUNDS != 0 {
                *bits |= if *bits & HELD != 0 { LISTED } else { SEEN };
            }
            if *bits & FUNDED != 0 {
                *bits |= HIGH;
            }
        }
    }

    fn known(&self, path: &str, frozen: u16) -> u16 {
        frozen | self.facts.paths.get(path).copied().unwrap_or(0)
    }

    fn values(&mut self, values: &[E], env: &Env) -> Vec<V> {
        let mut out: Vec<V> = values.iter().map(|e| self.eval(e, env)).collect();
        if let (Some(E::Call(_) | E::Rest), Some(more)) = (values.last(), out.last().and_then(|v| v.more.clone())) {
            out.extend(more.iter().cloned());
        }
        out.iter_mut().for_each(|v| v.more = None);
        out
    }

    fn list(&mut self, values: &[E], n: usize, env: &Env) -> Vec<V> {
        let mut out = self.values(values, env);
        let more = match (values.last(), out.last()) {
            (Some(E::Call(_)), Some(v)) if out.len() == values.len() => V { client: v.client.clone(), keys: v.keys.clone(), db: v.db.clone(), tells: v.tells, ..V::default() },
            _ => V::of(What::Nil),
        };
        while out.len() < n {
            out.push(more.clone());
        }
        out
    }

    fn function(&mut self, f: &Rc<Func>, env: &Env) -> V {
        self.keep();
        self.captured.push(env.clone());
        let v = V::of(What::Func(f.clone(), env.clone(), self.file));
        if self.seen.insert(Rc::as_ptr(f)) {
            self.made.push(v.clone());
        }
        v
    }

    fn eval(&mut self, e: &E, env: &Env) -> V {
        if !self.step() {
            return V::default();
        }
        match e {
            E::Nil => V::of(What::Nil),
            E::Bool(b) => V::of(What::Bool(*b)),
            E::Num(_, n) => V::of(What::Num(*n)),
            E::Str(s) => V { holds: if sec04::packed(s) { sec04::PACKED } else { 0 }, ..V::of(What::Str(s.clone())) },
            E::Rest => self.name("...", env),
            E::Name(n) => self.name(n, env),
            E::Func(f) => self.function(f, env),
            E::Index(base, key) => {
                let (base, key) = (self.eval(base, env), self.eval(key, env));
                self.index(base, &key)
            }
            E::Call(c) => self.invoke(c, env),
            E::Not(e) => {
                let v = self.eval(e, env);
                let what = match v.what {
                    What::Bool(b) => What::Bool(!b),
                    What::Nil => What::Bool(true),
                    What::Here(b) => What::Here(!b),
                    _ => What::Some,
                };
                V { when: Some(Rc::new((holds(&v, false), holds(&v, true)))), ..V::of(what) }
            }
            E::Neg(e) => {
                let v = self.eval(e, env);
                V { client: v.client.into_iter().map(|(p, b)| (p, b & NUMBER)).collect(), ..V::default() }
            }
            E::Len(e) => {
                let v = self.eval(e, env);
                match v.what {
                    What::Dist(..) => v,
                    _ => V { db: v.db, tells: v.tells, ..V::default() },
                }
            }
            E::Bin(op, a, b) => self.binary(*op, a, b, env),
            E::Table(fields) => {
                let (mut t, mut nth) = (Table { fresh: self.running, ..Table::default() }, 0);
                for (at, (key, value)) in fields.iter().enumerate() {
                    let key = match key {
                        Some(k) => self.eval(k, env).key(),
                        None => {
                            nth += 1;
                            Some(nth.to_string().into())
                        }
                    };
                    let all = at + 1 == fields.len() && matches!(value, E::Rest | E::Call(_));
                    let mut value = self.eval(value, env);
                    if let Some(more) = value.more.take().filter(|_| all && nth > 0) {
                        t.fields.extend(more.iter().enumerate().map(|(i, v)| ((nth + i + 1).to_string().into(), v.clone())));
                    }
                    match key {
                        Some(k) => _ = t.fields.insert(k, value),
                        None => t.any = Some(if let Some(old) = t.any.take() { old.shallow_or(value) } else { value }),
                    }
                }
                let bytes = nth >= sec04::BYTES && t.fields.len() == nth && t.fields.values().all(|v| matches!(v.what, What::Num(n) if n.fract() == 0.0));
                V { holds: if bytes { sec04::PACKED } else { 0 }, ..self.table(t) }
            }
        }
    }

    fn name(&mut self, n: &str, env: &Env) -> V {
        if let Some(scope) = env.holder(n) {
            return scope.names.borrow()[n].0.clone();
        }
        match n {
            "source" => {
                let v = self.source.clone();
                // FXServer resets the global once the handler returns or waits.
                if self.waits > 0 && v.is_own() && self.record {
                    self.site("#source".into(), None, vec![], self.at, None);
                }
                v
            }
            "_G" | "_ENV" => V::ext("_G"),
            "GlobalState" => V::of(What::Bag(Who::Other)),
            _ => V::ext(n),
        }
    }

    fn index(&mut self, mut base: V, key: &V) -> V {
        base.client.retain(|p, _| self.known(p, 0) & OURS == 0);
        merge(&mut self.facts.paths, &base.keys);
        let field = key.key();
        let mut tells = key.tells & (PERM | JOB | GRADE);
        if key.is_own() {
            tells |= STATE;
        }
        match &base.what {
            What::Player(who, path) => {
                let Some(field) = field else { return V::tells(base.tells) };
                return match &*field {
                    "source" | "playerId" => V { client: base.client.clone(), ..V::of(What::Id(who.clone())) },
                    "identifier" | "citizenid" | "license" | "cid" => V::of(What::Ident(who.clone())),
                    "job" | "gang" | "jobs" if *who == Who::Own => V::tells(PERM | JOB),
                    "group" | "permission" if *who == Who::Own => V::tells(PERM),
                    "money" | "accounts" | "count" | "amount" | "items" | "inventory" if *who == Who::Own => V::tells(FUNDS),
                    "name" | "charinfo" | "firstname" | "lastname" => V::of(What::PlayerName),
                    _ => V { client: base.client.clone(), ..V::of(What::Player(who.clone(), join(path, &field))) },
                };
            }
            What::Table(t) => {
                let of = |t: &Table| match &field {
                    Some(k) => t.fields.get(k).cloned().or_else(|| t.any.clone()),
                    None => t.any.iter().chain(t.fields.values()).cloned().reduce(V::shallow_or),
                };
                let found = base.tables().filter_map(|t| of(&t.borrow())).reduce(V::shallow_or);
                let t = t.borrow();
                self.total += if field.is_none() { t.fields.len() } else { 0 };
                let mut v = found.unwrap_or(V { what: if t.open || field.is_none() { What::Some } else { What::Nil }, ..V::default() });
                if matches!(v.what, What::Nil) || (field.is_none() && matches!(v.what, What::Bool(_))) {
                    v.what = What::Some;
                }
                v.tells |= tells;
                v.kept |= !t.fresh || base.kept;
                v.holds |= base.holds;
                v.keys.extend(key.client.keys().map(|p| (p.clone(), if t.open { SEEN } else { LISTED })));
                v.keys.extend(base.keys.clone());
                return v;
            }
            What::Ext(n) if base.client.is_empty() => {
                return match field {
                    Some(f) if **n == *"_G" => {
                        if key.holds & sec04::PACKED != 0 && sec04::telling(&f) {
                            self.backdoor(self.at, sec04::HIDDEN_CALL);
                        }
                        self.name(&f, &self.globals.clone())
                    }
                    Some(f) => V { tells: base.tells, ..V::ext(&join(n, &f)) },
                    None => V { keys: listed(&key.client), tells, ..V::default() },
                };
            }
            What::Pos(_) => return base,
            What::Bag(who) => {
                return match field.as_deref() {
                    Some("state" | "set") => base,
                    // Its player may write it unless `sv_stateBagStrictMode` is on, so it proves nothing.
                    Some(k) if *who != Who::Other => {
                        self.site("#state".into(), Some(who.clone()), vec![V::of(What::Str(k.into()))], self.at, None);
                        V::default()
                    }
                    _ => V::default(),
                };
            }
            _ if base.client.is_empty() && base.db.as_ref().is_some_and(|q| !q.own) && matches!(field.as_deref(), Some("owner" | "identifier" | "citizenid" | "license")) => {
                return V { db: base.db, keys: base.keys, ..V::of(What::Ident(Who::Other)) };
            }
            _ => {}
        }
        let step = field.as_deref().unwrap_or("*");
        if step.starts_with("grade") || step.eq_ignore_ascii_case("isboss") {
            tells |= GRADE;
        }
        if matches!(step, "headers" | "address") && base.client.keys().any(|p| p.ends_with("#0")) {
            self.site(format!("#{step}").into(), None, vec![], self.at, None);
        }
        let mut keys = listed(&key.client);
        if !base.client.is_empty() {
            keys.clear();
        }
        if base.tells & FUNDS != 0 {
            merge(&mut keys, &base.keys);
        }
        V { client: children(&base.client, step), keys, tells: base.tells | tells, holds: base.holds(), db: base.db, kept: base.kept, ..V::default() }
    }

    fn binary(&mut self, op: Op, a: &E, b: &E, env: &Env) -> V {
        let left = self.eval(a, env);
        if let (What::Here(here), Op::And | Op::Or) = (&left.what, op) {
            return if *here == (op == Op::And) { self.eval(b, env) } else { left };
        }
        match op {
            Op::And | Op::Or => {
                let known = holds(&left, op == Op::And);
                let before = self.facts.clone();
                self.facts = before.clone().and(&known);
                self.facts.dead = false;
                let right = self.eval(b, env);
                self.facts = before;
                let when = if op == Op::And {
                    (known.clone().and(&holds(&right, true)), holds(&left, false).or(&known.and(&holds(&right, false))))
                } else {
                    (holds(&left, true).or(&known.clone().and(&holds(&right, true))), known.and(&holds(&right, false)))
                };
                let when = if [&left, &right].iter().any(|v| v.tells & PERM != 0 || v.when.as_ref().is_some_and(|w| (w.0.sender | w.1.sender) & (PERM | ASKED) != 0)) {
                    let soft = |mut f: Facts| {
                        f.sender |= if f.dead { 0 } else { ASKED };
                        f
                    };
                    (soft(when.0), soft(when.1))
                } else {
                    when
                };
                let unset = matches!((&left.what, &right.what), (What::Ext(n), What::Table(t)) if !n.contains(['.', '#']) && t.borrow().fields.is_empty());
                let either = op == Op::Or;
                let sides = [holds(&left, either), holds(&right, either)];
                let compared: Paths = sides.iter().flat_map(|f| &f.paths).filter(|(_, bits)| *bits & LISTED != 0).map(|(p, _)| (p.clone(), PARTLY)).collect();
                let when = if either { (partly(when.0, &compared), when.1) } else { (when.0, partly(when.1, &compared)) };
                let tells = if op == Op::And { right.tells } else if right.client.is_empty() && matches!(right.what, What::Num(_) | What::Str(_) | What::Bool(_)) { left.tells } else { left.tells & right.tells };
                let mut v = if op == Op::And || left.falsy() || unset { right } else { left.or(right) };
                v.when = Some(Rc::new(when));
                (v.tells, v.keys) = (tells & !(STATE | TIME), Paths::new());
                return v;
            }
            _ => {}
        }
        let right = self.eval(b, env);
        match op {
            Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge => {
                if let (What::Ext(n), What::Str(s), Some(client)) = (&left.what, &right.what, self.client)
                    && matches!(&**n, "lib.context" | "xLib.context")
                {
                    return V::of(What::Here((**s == *if client { "client" } else { "server" }) == (op == Op::Eq)));
                }
                if matches!(op, Op::Eq | Op::Ne) && (left.str().is_none() && right.str().is_some_and(sec04::person) || right.str().is_none() && left.str().is_some_and(sec04::person)) {
                    self.backdoor(self.at, sec04::PERSON);
                }
                self.sent_position(&left, &right);
                let (yes, no) = (self.compared(op, &left, &right, true), self.compared(op, &left, &right, false));
                V { when: Some(Rc::new((yes, no))), ..V::default() }
            }
            Op::Concat => {
                let holds = left.holds() | right.holds();
                let mut v = V { glued: true, holds, ..V::default() };
                if let (Some(a), Some(b)) = (left.str(), right.str())
                    && a.len() + b.len() <= TEXT
                {
                    return V { holds, ..V::of(What::Str(format!("{a}{b}").into())) };
                }
                let (a, b) = (left.text(), right.text());
                v.like = (a.len() + b.len() <= TEXT).then(|| format!("{a}{b}").into());
                if matches!(left.what, What::PlayerName) || matches!(right.what, What::PlayerName) {
                    v.what = What::PlayerName;
                }
                if left.is_remote() || right.is_remote() {
                    v.what = What::Ext(REMOTE.into());
                }
                v.client = left.client;
                merge(&mut v.client, &right.client);
                v.db = left.db.or(right.db);
                v
            }
            _ => {
                if let (Op::Sub, Some(x), Some(y)) = (op, position(&left), position(&right))
                    && (matches!(left.what, What::Pos(_)) || matches!(right.what, What::Pos(_)))
                {
                    return V::of(What::Dist(x, y));
                }
                let by_server = |v: &V| v.client.is_empty() && !matches!(v.what, What::Num(n) if n < 2.0);
                let by_server = by_server(&left) || by_server(&right);
                let kept = (left.kept || right.kept) && [&left, &right].iter().all(|v| v.kept || v.client.is_empty());
                let mut client = left.client;
                merge(&mut client, &right.client);
                if op == Op::Math && matches!(right.what, What::Num(n) if n > 0.0) {
                    client.values_mut().for_each(|b| *b |= LOW | HIGH);
                }
                let scaled = if op == Op::Mul && by_server { SCALED } else { 0 };
                client.values_mut().for_each(|b| *b |= NUMBER | scaled);
                V { client, kept, tells: left.tells | right.tells, holds: left.holds | right.holds, ..V::default() }
            }
        }
    }

    fn sent_position(&mut self, a: &V, b: &V) {
        for v in [a, b] {
            if let What::Dist(x, y) = &v.what
                && let (Who::Own, Who::Sent(p)) | (Who::Sent(p), Who::Own) = (x, y)
                && p.iter().all(|(p, bits)| self.known(p, *bits) & LISTED == 0)
            {
                let kept = !p.keys().all(|p| p.starts_with(&format!("{}#", self.entry)));
                let sent = V { client: p.clone(), kept, ..V::default() };
                self.site("#position".into(), None, vec![sent], self.at, None);
            }
        }
    }

    fn compared(&self, op: Op, a: &V, b: &V, truth: bool) -> Facts {
        let (op, a, b) = match op {
            Op::Gt => (Op::Lt, b, a),
            Op::Ge => (Op::Le, b, a),
            _ => (op, a, b),
        };
        let mut facts = Facts::default();
        if matches!(op, Op::Eq | Op::Ne) {
            let same = (op == Op::Eq) == truth;
            if let ((What::Type(p), What::Str(t)) | (What::Str(t), What::Type(p)), true) = ((&a.what, &b.what), same) {
                let bits = match &**t {
                    "number" => NUMBER | PLAIN,
                    "string" | "boolean" => PLAIN,
                    _ => 0,
                };
                facts.paths = p.keys().map(|p| (p.clone(), bits)).collect();
                return facts;
            }
            for (v, other) in [(a, b), (b, a)] {
                match other.what {
                    What::Nil | What::Bool(false) => return holds(v, !same),
                    What::Bool(true) => return holds(v, same),
                    What::Str(ref s) if s.is_empty() && v.db.is_some() => return holds(v, !same),
                    What::Num(0.0) if v.db.is_some() => return holds(v, !same),
                    What::Num(0.0) if v.tells & FUNDS != 0 && v.client.is_empty() => {
                        facts.sender |= if same { 0 } else { FUNDS };
                        facts.funds_at = self.waits;
                        return facts;
                    }
                    What::Num(0.0) if v.is_own() => {
                        facts.sender |= if same { PERM } else { 0 };
                        return facts;
                    }
                    _ => {}
                }
            }
            let told = a.tells | b.tells;
            facts.sender |= if same { told } else { told & (STATE | TIME) };
            facts.state_at = if facts.sender & STATE != 0 { self.waits } else { 0 };
            if !same {
                return facts;
            }
            for (v, other) in [(a, b), (b, a)] {
                if other.kept && !other.client.is_empty() {
                    let bounds = other.client.values().fold(LOW | HIGH, |all, b| all & b);
                    v.client.keys().for_each(|p| *facts.paths.entry(p.clone()).or_default() |= bounds);
                }
                if let (Some(q), What::Num(n)) = (&v.db, &other.what)
                    && *n > 0.0
                {
                    facts = facts.and(&found(q));
                }
                if other.client.is_empty() {
                    let mine = if self.facts.sender & MINE != 0 { OWNED } else { 0 };
                    for p in v.client.keys() {
                        *facts.paths.entry(p.clone()).or_default() |= LISTED | LOW | HIGH | mine;
                    }
                }
                if other.is_own() && !v.is_own() && v.client.is_empty() {
                    if v.db.is_none() {
                        facts.sender |= STATE;
                        facts.state_at = self.waits;
                    }
                    facts.sender |= MINE;
                    for (p, bits) in self.facts.paths.iter().filter(|(_, b)| **b & LISTED != 0) {
                        *facts.paths.entry(p.clone()).or_default() |= bits | OWNED;
                    }
                    let named = v.keys.keys().chain(v.db.iter().flat_map(|q| q.columns.iter().filter(|c| c.filter).flat_map(|c| c.value.client.keys())));
                    for p in named {
                        *facts.paths.entry(p.clone()).or_default() |= OWNED | LISTED;
                    }
                }
            }
            return facts;
        }
        let (small, big) = if truth { (a, b) } else { (b, a) };
        facts.sender |= (a.tells | b.tells) & !FUNDS;
        if let What::Dist(x, y) = &small.what {
            match (x, y) {
                (Who::Own, Who::Other) | (Who::Other, Who::Own) => facts.sender |= NEAR,
                (Who::Own | Who::Other, Who::Target(p)) | (Who::Target(p), Who::Own | Who::Other) => p.keys().for_each(|p| _ = facts.paths.insert(p.clone(), CHECKED)),
                _ => {}
            }
        }
        if let Some(q) = big.db.as_ref().filter(|_| matches!(small.what, What::Num(n) if n >= 0.0)) {
            facts = facts.and(&found(q));
        }
        if matches!(big.what, What::Num(n) if (0.0..=1.0).contains(&n)) {
            facts.sender |= absent(small);
        }
        if big.tells & FUNDS != 0 {
            merge(&mut facts.paths, &big.keys);
            facts.sender |= FUNDS;
            facts.funds_at = self.waits;
        }
        let limited = |v: &V| v.client.keys().filter(|_| v.picked || v.client.len() == 1).cloned().collect::<Vec<_>>();
        if big.client.is_empty() || big.kept {
            for p in limited(small) {
                *facts.paths.entry(p).or_default() |= if big.tells & FUNDS != 0 { FUNDED } else { HIGH };
            }
        }
        if small.client.is_empty() && !matches!(small.what, What::Num(n) if n < 0.0) {
            for p in limited(big) {
                *facts.paths.entry(p).or_default() |= LOW;
            }
        }
        facts
    }

    fn runs(&mut self, name: &str, args: &[V], byte: usize) {
        let own = self.own.strip_prefix("exports.").and_then(|n| n.strip_suffix('.')).unwrap_or_default();
        let hit = if (RUNS.contains(&name) || name == "ExecuteCommand") && args.first().is_some_and(V::is_remote) {
            Some(sec04::REMOTE_CODE)
        } else {
            sec04::call(name, args, own)
        };
        if let Some(hit) = hit {
            self.backdoor(byte, hit);
        }
    }

    fn backdoor(&mut self, byte: usize, hit: sec04::Hit) {
        self.backdoors.entry((self.file, byte)).and_modify(|old| *old = (*old).max(hit)).or_insert(hit);
    }

    fn site(&mut self, name: Name, player: Option<Who>, args: Vec<V>, byte: usize, query: Option<Rc<sql::Query>>) {
        if self.record {
            self.keep();
            let (facts, turns) = (self.facts.clone(), self.turns.clone());
            self.sites.push(Site { file: self.file, byte, name, player, args, facts, waits: self.waits, query, known: false, inner: false, turns, calls: self.calls.clone() });
        }
    }

    fn invoke(&mut self, c: &Call, env: &Env) -> V {
        self.at = c.byte;
        let mut callee = self.eval(&c.callee, env);
        let receiver = c.method.as_ref().map(|_| callee.clone());
        if let Some(m) = &c.method {
            callee = self.index(callee, &V::of(What::Str(m.clone())));
        }
        let mut args = self.values(&c.args, env);
        self.at = c.byte;
        let name: Name = match &callee.what {
            What::Ext(n) => n.clone(),
            What::Player(_, path) => path.clone(),
            _ => match (&c.method, spelled(&c.callee)) {
                (Some(m), base) => join(&base.unwrap_or_default(), m),
                (None, base) => base.unwrap_or_default().into(),
            },
        };
        let name = match &*name {
            n if n.starts_with(['#', '[']) && !n.contains('.') && !callee.is_remote() => "".into(),
            "TriggerLatentClientEvent" | "TriggerLatentServerEvent" => {
                if args.len() > 2 {
                    args.remove(if &*name == "TriggerLatentClientEvent" { 2 } else { 1 });
                }
                name.replace("Latent", "").into()
            }
            _ => name,
        };
        if !matches!(callee.what, What::Func(..)) {
            self.runs(&name, &args, c.byte);
        }
        if self.registers(&name, &args, c.byte) {
            return V::default();
        }
        if let What::Player(who, _) = &callee.what {
            let who = who.clone();
            self.site(name.clone(), Some(who.clone()), args.clone(), c.byte, None);
            return self.asked_player(&name, who, &args);
        }
        if let Some(mut v) = self.known_call(&name, receiver.as_ref(), &args) {
            v.holds |= args.iter().chain(&receiver).fold(0, |bits, a| bits | a.carries());
            if name.starts_with("GetConvar") {
                self.site(name, None, args, c.byte, None);
            }
            return v;
        }
        if let What::Reply = callee.what {
            self.site("#reply".into(), None, args, c.byte, None);
            return V::default();
        }
        if let (What::Bag(who), Some("set")) = (&callee.what, c.method.as_deref()) {
            self.site("#bag".into(), Some(who.clone()), args, c.byte, None);
            return V::default();
        }
        if let Some(f) = name.strip_prefix(&self.own).and_then(|n| self.exports.get(n)) {
            callee = f.clone();
        } else if let What::Func(..) = callee.what
            && let Some(r) = receiver
        {
            args.insert(0, r);
            return self.inside(&name, &callee, args, c.byte);
        }
        if let What::Func(..) = callee.what {
            return self.inside(&name, &callee, args, c.byte);
        }
        self.outside(name, receiver, args, c.byte)
    }

    fn inside(&mut self, name: &Name, callee: &V, args: Vec<V>, byte: usize) -> V {
        let at = self.sites.len();
        self.site(name.clone(), None, args.clone(), byte, None);
        if let Some(s) = self.sites.get_mut(at) {
            s.known = true;
        }
        let mut asked = Facts::default();
        if args.iter().any(V::is_own) {
            asked.paths = args.iter().flat_map(|a| a.client.keys()).map(|p| (p.clone(), SEEN)).collect();
            asked.sender = if asked.paths.is_empty() { 0 } else { ASKED };
        }
        let mut v = self.call(callee, args);
        if let (Some(when), Some(s)) = (&v.when, self.sites.get_mut(at)) {
            for p in s.args.iter().flat_map(|a| a.client.keys()) {
                if let Some(bits) = when.0.paths.get(p) {
                    *s.facts.paths.entry(p.clone()).or_default() |= bits;
                }
            }
        }
        if self.sites.get(at + 1..).is_some_and(|inner| inner.iter().any(|s| deal(s).is_some())) {
            self.sites[at].inner = true;
        }
        if !asked.paths.is_empty() && let Some(when) = &v.when {
            v.when = Some(Rc::new((when.0.clone().and(&asked), when.1.clone())));
        }
        if limits(name) {
            v.tells |= TIME;
        }
        if permission(name) {
            v.tells |= PERM;
        }
        if manages(name) {
            v.tells |= PERM | JOB | GRADE;
        }
        v
    }

    fn call(&mut self, callee: &V, args: Vec<V>) -> V {
        if !callee.also.is_empty() {
            let start = self.facts.clone();
            let mut ends: Vec<(V, Facts)> = Vec::new();
            for f in std::iter::once(&V::of(callee.what.clone())).chain(&callee.also) {
                self.facts = start.clone();
                let v = self.call(f, args.clone());
                ends.push((v, std::mem::take(&mut self.facts)));
            }
            let (v, facts) = ends.into_iter().reduce(|a, b| (a.0.or(b.0), a.1.or(&b.1))).unwrap_or_default();
            self.facts = facts;
            return v;
        }
        let What::Func(f, env, file) = &callee.what else { return V::default() };
        let here = Rc::as_ptr(f);
        if self.stack.len() >= DEPTH && !self.stack.contains(&here) {
            self.cut();
        }
        if self.stack.len() >= DEPTH || self.stack.iter().filter(|p| **p == here).count() > 1 {
            return V { client: args.iter().fold(Paths::new(), |mut all, a| { merge(&mut all, &a.client); all }), ..V::default() };
        }
        let scope = self.scope(env);
        let mut args = args.into_iter();
        for p in &f.params {
            let mut v = args.next().unwrap_or(V::of(What::Nil));
            if **p == *"..." && args.len() > 0 {
                v.more = Some(Rc::new(args.by_ref().collect()));
            }
            scope.names.borrow_mut().insert(p.clone(), (v, self.conds));
        }
        let depth = self.calls.len();
        if !self.stack.is_empty() {
            self.calls.push((self.file, self.at));
        }
        let caller = (std::mem::replace(&mut self.file, *file), self.at);
        self.stack.push(here);
        self.entered.insert(here);
        self.returns.push(Vec::new());
        let (jumps, waited) = (std::mem::take(&mut self.jumps), std::mem::take(&mut self.waited));
        let falls = self.block(&f.body, &scope);
        self.waits = self.waits.max(self.waited);
        (self.jumps, self.waited) = (jumps, waited);
        let mut returns = self.returns.pop().unwrap_or_default();
        self.stack.pop();
        (self.file, self.at) = caller;
        self.calls.truncate(depth);
        if falls {
            returns.push((V::of(What::Nil), self.facts.clone()));
        }
        self.facts = returns.iter().map(|(_, f)| f.clone()).reduce(|a, b| a.or(&b)).unwrap_or_default();
        self.facts.dead = false;
        let when = |truth: bool| returns.iter().map(|(v, f)| f.clone().and(&holds(v, truth))).reduce(|a, b| a.or(&b)).unwrap_or_default();
        let when = Rc::new((when(true), when(false)));
        let mut v = returns.into_iter().map(|(v, _)| v).reduce(V::or).unwrap_or_default();
        v.when = Some(when);
        v
    }

    fn registers(&mut self, name: &str, args: &[V], byte: usize) -> bool {
        let text = |i: usize| args.get(i).and_then(|v| v.str()).map(Name::from);
        let command = |open: bool| if open { Kind::Command } else { Kind::Admin };
        let (kind, at, waiting) = match name {
            "RegisterNetEvent" | "RegisterServerEvent" => {
                self.net.extend(text(0).map(|n| (n, self.arms.clone())));
                (Kind::Event, 1, false)
            }
            "AddEventHandler" => (Kind::Event, 1, true),
            "exports" if args.len() == 2 => {
                if let Some(n) = text(0) {
                    self.exports.insert(n, args[1].clone());
                }
                return true;
            }
            "lib.callback.register" => (Kind::Callback, 1, false),
            n if ends(n, "RegisterServerCallback") || ends(n, "Functions.CreateCallback") => (Kind::Callback, 1, false),
            n if ends(n, "RegisterUsableItem") || ends(n, "Functions.CreateUseableItem") => (Kind::Item, 1, false),
            "SetHttpHandler" => (Kind::Http, 0, false),
            "RegisterNUICallback" | "RegisterNuiCallback" => (Kind::Nui, 1, false),
            "RegisterCommand" => (command(args.get(2).is_none_or(V::falsy)), 1, false),
            n if ends(n, "RegisterCommand") => (command(args.get(1).is_some_and(everyone)), 2, false),
            n if ends(n, "Commands.Add") => (command(args.get(5).is_none_or(|v| v.falsy() || everyone(v))), 4, false),
            "lib.addCommand" => (command(open_ox(args)), 2, false),
            _ => return false,
        };
        let Some(handler) = args.get(at) else { return true };
        let What::Func(f, ..) = &handler.what else { return true };
        // What `PerformHttpRequest` itself listens to (fivem `scheduler.lua`).
        if text(0).as_deref() == Some("__cfx_internal:httpResponse") {
            self.call(handler, vec![V::default(), V::default(), V::ext(REMOTE), V::ext(REMOTE)]);
            return true;
        }
        let mark = if n_esx(name) { "esx:" } else if name == "lib.callback.register" { "ox:" } else { "" };
        let label: Name = match text(0) {
            Some(t) if mark.is_empty() => t,
            t => format!("{mark}{}", t.unwrap_or_default()).into(),
        };
        if self.entries.iter().any(|(e, _)| e.byte == byte && e.file == self.file && e.name == label) {
            return true;
        }
        let entry = Entry { kind, name: label, file: self.file, byte, params: f.params.clone(), sites: Vec::new(), off: self.off > 0, id: 0, arms: self.arms.clone(), handler: handler.clone() };
        self.entries.push((entry, waiting));
        true
    }

    fn asked_player(&mut self, name: &str, who: Who, args: &[V]) -> V {
        let own = who == Who::Own;
        let method = name.rsplit('.').next().unwrap_or_default();
        let held = || V { keys: args.first().map(|a| a.client.keys().map(|p| (p.clone(), HELD)).collect()).unwrap_or_default(), ..V::tells(FUNDS) };
        match method {
            "getJob" if own => V::tells(PERM | JOB),
            "getJobGrade" if own => V::tells(PERM | JOB | GRADE),
            m if own && sinks::RIGHTS.contains(&m) => V::tells(PERM),
            m if own && sinks::HOLDS.contains(&m) => held(),
            m if own && sinks::HAS.contains(&m) => {
                V { when: Some(Rc::new((Facts { sender: FUNDS, funds_at: self.waits, ..Facts::default() }, Facts::default()))), ..held() }
            }
            // QBCore and ESX Legacy answer whether it worked.
            m if (m.starts_with("remove") || m.starts_with("Remove")) && own => V::tells(TAKEN),
            "getIdentifier" => V::of(What::Ident(who)),
            "getCoords" => V::of(What::Pos(who)),
            "getName" => V::of(What::PlayerName),
            "get" | "getMeta" | "GetMetaData" if own => V { keys: args.first().map(|a| listed(&a.client)).unwrap_or_default(), ..V::tells(STATE) },
            _ => V::default(),
        }
    }

    fn known_call(&mut self, name: &str, receiver: Option<&V>, args: &[V]) -> Option<V> {
        let first = args.first().cloned().unwrap_or_default();
        let mark = |mut v: V, bits: u16| {
            v.client.values_mut().for_each(|b| *b |= bits);
            v
        };
        let mixed = || {
            let mut client = Paths::new();
            args.iter().chain(receiver).for_each(|a| merge(&mut client, &a.client));
            client
        };
        if ACCESSORS.iter().any(|a| ends(name, a)) {
            return Some(V::of(What::Player(first.who(), "".into())));
        }
        Some(match name {
            "IsDuplicityVersion" => V::of(What::Here(!self.client?)),
            "require" | "lib.require" | "xLib.require" | "lib.load" | "xLib.load" | "dofile" => {
                let file = crate::server::module(self.files.iter().map(|f| f.1), first.str()?, self.resource)?;
                let at = self.files.iter().position(|f| f.1 == file)?;
                self.module(at)
            }
            "tonumber" | "math.floor" | "math.ceil" | "math.tointeger" | "ESX.Math.Round" | "math.round" | "lib.math.round" => mark(first, NUMBER),
            "tostring" => mark(first, PLAIN),
            "type" | "math.type" => V::of(What::Type(first.client)),
            "ESX.Math.Trim" | "string.upper" | "string.lower" | "string.sub" | "string.gsub" | "json.decode"
            | "table.clone" | "lib.table.deepclone" | "table.deepclone" | "ESX.Table.Clone" | "msgpack.unpack" | "joaat" | "GetHashKey" => first,
            "table.unpack" | "unpack" => {
                let What::Table(t) = &first.what else { return Some(first) };
                let mut values: Vec<V> = (1..).map_while(|i: usize| t.borrow().fields.get(i.to_string().as_str()).cloned()).collect();
                if values.is_empty() || args.len() > 1 {
                    return Some(first);
                }
                let mut v = values.remove(0);
                v.more = Some(Rc::new(values));
                v
            }
            "json.encode" | "msgpack.pack" | "table.concat" => V { client: first.deep(), ..V::default() },
            "math.abs" => mark(first, LOW | NUMBER),
            "math.min" | "math.max" => {
                let bits = if name == "math.min" { HIGH } else { LOW };
                let bounded = args.iter().any(|a| a.client.is_empty() && !matches!(a.what, What::Num(n) if n < 0.0));
                let mut v = V { client: mixed(), ..V::default() };
                v.client.values_mut().for_each(|b| *b |= NUMBER | if bounded { bits } else { 0 });
                v
            }
            "math.clamp" | "lib.math.clamp" | "Clamp" => mark(first, LOW | HIGH | NUMBER),
            "os.time" | "GetGameTimer" | "os.clock" | "os.date" => V::tells(TIME),
            "select" => match first.what {
                What::Num(n) if n >= 1.0 => args.get(n as usize).cloned().unwrap_or_default(),
                _ => V::default(),
            },
            "math.random" | "string.len" | "print" | "#" => V::default(),
            "string.format" => {
                let what = if args.iter().any(|a| matches!(a.what, What::PlayerName)) { What::PlayerName } else { What::Some };
                V { client: mixed(), glued: args.len() > 1, like: filled(&first, args.get(1..).unwrap_or_default()), ..V::of(what) }
            }
            "next" | "rawget" => {
                let (_, value) = self.element(&first);
                V { tells: first.tells, ..value }
            }
            "table.insert" => {
                if let Some(v) = args.last().filter(|_| args.len() > 1) {
                    let v = self.frozen(v.clone());
                    for t in first.read() {
                        let old = t.borrow_mut().any.take();
                        t.borrow_mut().any = Some(if let Some(old) = old { old.among(v.clone()) } else { v.clone() });
                    }
                }
                V::default()
            }
            "assert" => {
                let mut known = holds(&first, true);
                known.dead = false;
                self.facts = std::mem::take(&mut self.facts).and(&known);
                first
            }
            "pcall" | "xpcall" => {
                let skip = if name == "pcall" { 1 } else { 2 };
                if let What::Ext(f) = &first.what {
                    self.runs(f, args.get(skip..).unwrap_or_default(), self.at);
                }
                self.call(&first, args.iter().skip(skip).cloned().collect())
            }
            "string.char" => {
                let text: Option<String> = args.iter().map(|a| if let What::Num(n) = a.what { char::from_u32(n as u32) } else { None }).collect();
                text.map_or(V::default(), unpacked)
            }
            "string.reverse" if first.str().is_some() => unpacked(first.str()?.chars().rev().collect()),
            "GetPlayerPed" | "NetworkGetEntityFromNetworkId" | "NetToVeh" | "NetToEnt" | "GetVehiclePedIsIn" => V::of(What::Ped(first.who())),
            "GetEntityCoords" => V::of(What::Pos(first.who())),
            "vector3" | "vec3" | "vector4" | "vec4" | "vec" | "vector2" | "vec2" => {
                let who = args.iter().find_map(|a| position(a).filter(|w| *w != Who::Other)).unwrap_or(Who::Other);
                V { client: mixed(), ..V::of(What::Pos(who)) }
            }
            "GetPlayerName" => V::of(What::PlayerName),
            "Player" | "Entity" => V::of(What::Bag(first.who())),
            _ if ends(name, "GetExtendedPlayers") => {
                let any = Some(V::of(What::Player(Who::Other, "".into())));
                self.table(Table { any, fresh: true, ..Table::default() })
            }
            "GetPlayerIdentifierByType" | "GetPlayerIdentifier" | "GetPlayerIdentifiers" | "ESX.GetIdentifier" => V::of(What::Ident(first.who())),
            "GetConvar" => V { holds: first.str().map_or(0, sec04::convar), ..V::default() },
            "LoadResourceFile" => V { holds: sec04::reads(&args.get(1).map(V::text).unwrap_or_default()), ..V::default() },
            "GetCurrentResourceName" => V { like: Some(sec04::OWN.into()), ..V::default() },
            "GetPlayerEndpoint" | "GetPlayerToken" => V { holds: sec04::PEOPLE, ..V::default() },
            "GetResourceByFindIndex" => V { like: Some(sec04::ANY.into()), ..V::default() },
            "GetResourcePath" => V { like: Some(format!("{}{}", sec04::PATH, first.text()).into()), ..V::default() },
            "GetConvarInt" | "GetResourceState" => V::default(),
            _ if matches!(name, "exports.es_extended.getSharedObject" | "exports.es_extended.getSharedObject()") => V::ext("ESX"),
            _ if matches!(name, "exports.qb-core.GetCoreObject" | "exports.qbx-core.GetCoreObject") => V::ext("QBCore"),
            _ => {
                let r = receiver?;
                let method = name.rsplit('.').next().unwrap_or_default();
                match method {
                    "reverse" if r.str().is_some() => unpacked(r.str()?.chars().rev().collect()),
                    "fromhex" | "fromHex" if r.str().is_some() => unpacked(sec04::unhex(r.str()?)?),
                    _ if matches!(r.what, What::Ext(_) | What::Func(..) | What::Table(_)) => return None,
                    "format" => V { client: mixed(), glued: true, like: filled(r, args), ..V::default() },
                    "upper" | "lower" | "sub" | "gsub" | "gmatch" | "match" | "rep" | "reverse" => V { client: r.client.clone(), ..V::default() },
                    "find" | "len" | "byte" => V::default(),
                    _ => return None,
                }
            }
        })
    }

    fn outside(&mut self, name: Name, receiver: Option<V>, args: Vec<V>, byte: usize) -> V {
        let query = sql::read(&name, &args, self.waits).map(Rc::new);
        self.site(name.clone(), None, args.clone(), byte, query.clone());
        if matches!(&*name, "Wait" | "Citizen.Wait" | "Citizen.Await") || name.ends_with(".await") || name.contains(".Sync.") || name.ends_with("_async") {
            self.waits += 1;
        }
        if &*name == "Citizen.Await" {
            return args.first().and_then(|p| p.field("value")).unwrap_or_default();
        }
        if &*name == "promise.new" {
            return self.table(Table::default());
        }
        // ESX addons hand a society's account, inventory or data to the callback.
        if &*name == "TriggerEvent"
            && let Some(event) = args.first().and_then(|a| a.str())
            && (event.starts_with("esx_addon") || event.starts_with("esx_datastore:get"))
            && let Some(f) = args.iter().find(|a| matches!(a.what, What::Func(..)))
        {
            let own = event.starts_with("esx_datastore") && args.get(2).is_some_and(V::is_own);
            let shared = V { keys: args.get(1).map(|a| { let mut k = a.client.clone(); merge(&mut k, &a.keys); k }).unwrap_or_default(), ..V::ext(if own { "#own" } else { "#shared" }) };
            let facts = self.facts.clone();
            self.call(f, vec![shared]);
            self.facts = facts;
            return V::default();
        }
        if &*name == "TriggerEvent" && let Some(event) = args.first().and_then(|a| a.str()) {
            let handlers: Vec<V> = self.entries.iter().filter(|(e, _)| e.kind == Kind::Event && &*e.name == event).map(|(e, _)| e.handler.clone()).collect();
            if !handlers.is_empty() {
                let source = std::mem::take(&mut self.source);
                for h in handlers {
                    let facts = self.facts.clone();
                    self.call(&h, args[1..].to_vec());
                    self.facts = facts;
                }
                self.source = source;
                return V::default();
            }
        }
        let result = V { db: query.clone(), ..V::default() };
        for f in args.iter().filter(|a| matches!(a.what, What::Func(..))) {
            let (facts, waits) = (self.facts.clone(), self.waits);
            self.waits += usize::from(!matches!(&*name, "table.sort" | "CreateThread" | "Citizen.CreateThread" | "TriggerEvent"));
            let shared = name.contains("getSharedObject") || matches!(args.first().and_then(|a| a.str()), Some("esx:getSharedObject"));
            let given = match &*name {
                _ if shared => vec![V::ext("ESX")],
                "PerformHttpRequest" => vec![V::default(), V::ext(REMOTE), V::ext(REMOTE)],
                _ => vec![result.clone()],
            };
            self.open();
            self.call(f, given);
            self.close();
            (self.facts, self.waits) = (facts, waits);
        }
        if query.is_some() {
            return result;
        }
        if let Some(from) = ["#shared", REMOTE].into_iter().find(|f| name.strip_prefix(f).is_some_and(|rest| rest.starts_with('.'))) {
            return V::ext(from);
        }
        if &*name == "PerformHttpRequestAwait" {
            return V { more: Some(Rc::new(vec![V::ext(REMOTE), V::ext(REMOTE)])), ..V::ext(REMOTE) };
        }
        if ends(&name, "resolve") && let Some(What::Table(t)) = receiver.as_ref().map(|r| &r.what) {
            let v = self.noted(args.into_iter().next().unwrap_or_default());
            let old = t.borrow_mut().fields.remove("value");
            let v = if let Some(old) = old { old.or(v) } else { v };
            t.borrow_mut().fields.insert("value".into(), v);
            return V::default();
        }
        let mut asked = Facts { sender: if args.iter().any(V::is_own) { ASKED } else { 0 }, ..Facts::default() };
        for a in &args {
            for p in a.client.keys() {
                asked.paths.insert(p.clone(), SEEN);
            }
            if let What::Player(Who::Target(p), _) | What::Id(Who::Target(p)) | What::Ped(Who::Target(p)) = &a.what {
                p.keys().for_each(|p| _ = asked.paths.insert(p.clone(), SEEN));
            }
        }
        let tells = if manages(&name) {
            PERM | JOB | GRADE
        } else if permission(&name) {
            PERM
        } else if limits(&name) {
            TIME
        } else if takes(&name) {
            TAKEN
        } else if counts(&name) {
            FUNDS
        } else {
            0
        };
        let mut holds = receiver.as_ref().map_or(0, V::holds);
        if sec04::encodes(&name) {
            holds |= args.iter().fold(0, |bits, a| bits | a.carries());
        }
        if sec04::unpacks(&name, args.iter().chain(&receiver)) {
            holds |= sec04::PACKED;
        }
        if matches!(&*name, "io.open" | "io.lines") {
            holds |= sec04::reads(&args.first().map(V::text).unwrap_or_default());
        }
        V { when: Some(Rc::new((asked, Facts::default()))), tells, holds, ..V::default() }
    }
}

/// How Luraph starts the code it loads. `sec04.obfuscator` already names these files.
const BYTECODE: &str = "\x1bLuaP";

fn unpacked(text: String) -> V {
    V { holds: if text.len() >= 4 && text != BYTECODE { sec04::PACKED } else { 0 }, ..V::of(What::Str(text.into())) }
}

fn filled(pattern: &V, args: &[V]) -> Option<Name> {
    let mut parts = pattern.str()?.split('%');
    let (mut out, mut args) = (parts.next()?.to_string(), args.iter());
    while let Some(part) = parts.next() {
        if part.is_empty() {
            out.push('%');
            out.push_str(parts.next().unwrap_or_default());
            continue;
        }
        let end = part.find(|c: char| c.is_ascii_alphabetic()).map_or(part.len(), |i| i + 1);
        out.push_str(&args.next().filter(|a| !a.either).map_or(sec04::GAP.into(), V::text));
        out.push_str(&part[end..]);
        if out.len() > TEXT {
            return None;
        }
    }
    Some(out.into())
}

const ACCESSORS: &[&str] = &[
    "GetPlayerFromId",
    "GetPlayerFromIdentifier",
    "ESX.Player",
    "Functions.GetPlayer",
    "Functions.GetPlayerByCitizenId",
    "exports.qb-core.GetPlayer",
    "exports.qbx_core.GetPlayer",
    "exports.qbx_core.GetPlayerByCitizenId",
    "exports.qb-core.GetPlayerByCitizenId",
    "Functions.GetPlayerByPhone",
    "Functions.GetPlayerByLicense",
    "exports.qb-core.GetPlayerByPhone",
    "exports.qbx_core.GetPlayerByPhone",
];

const REMOTE: &str = "#remote";

fn permission(name: &str) -> bool {
    let m = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    (m.contains("perm") && !["add", "remove", "set"].iter().any(|p| m.starts_with(p))) || m.contains("isadmin") || m.ends_with("aceallowed") || m == "getgroup"
}

fn manages(name: &str) -> bool {
    let m = name.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    m.starts_with("is") && m.contains("boss")
}

fn limits(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    ["ratelimit", "limiter", "cooldown", "throttle", "spam"].iter().any(|k| n.contains(k))
}

fn takes(name: &str) -> bool {
    let m = name.rsplit('.').next().unwrap_or_default();
    m.starts_with("Remove") || m.starts_with("remove")
}

fn counts(name: &str) -> bool {
    let m = name.rsplit('.').next().unwrap_or_default();
    matches!(m, "GetItemCount" | "GetItem" | "Search" | "HasItem" | "GetItemByName" | "GetMoney" | "GetAccountMoney" | "GetBalance")
}

pub fn ends(callee: &str, name: &str) -> bool {
    callee.strip_suffix(name).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

fn n_esx(name: &str) -> bool {
    name != "RegisterCommand" && ends(name, "RegisterCommand")
}

pub fn join(base: &str, field: &str) -> Name {
    if base.is_empty() || base.len() + field.len() > TEXT { field.into() } else { format!("{base}.{field}").into() }
}

pub fn spelled(e: &E) -> Option<String> {
    match e {
        E::Name(n) => Some(n.to_string()),
        E::Index(base, key) => match &**key {
            E::Str(k) => Some(format!("{}.{k}", spelled(base)?)),
            _ => None,
        },
        _ => None,
    }
}

fn children(paths: &Paths, field: &str) -> Paths {
    paths.iter().filter(|(p, _)| p.matches('.').count() < FIELDS).map(|(p, bits)| (format!("{p}.{field}").into(), bits & SEEN)).collect()
}

fn single(paths: &Paths) -> Option<Path> {
    let mut keys = paths.keys();
    keys.next().cloned().filter(|_| keys.next().is_none())
}

fn position(v: &V) -> Option<Who> {
    match &v.what {
        What::Pos(w) => Some(w.clone()),
        _ if !v.client.is_empty() => Some(Who::Sent(v.client.clone())),
        _ => Some(Who::Other),
    }
}

fn everyone(v: &V) -> bool {
    match &v.what {
        What::Table(_) => v.values().iter().all(|v| v.str() == Some("user")),
        _ => v.str() == Some("user"),
    }
}

/// ox_lib: a keyed properties table is open unless `restricted` is set; anything else is the old `(group, name, cb)`.
fn open_ox(args: &[V]) -> bool {
    match args.get(1) {
        Some(v) if matches!(&v.what, What::Table(t) if !t.borrow().fields.is_empty()) => v.field("restricted").is_none_or(|r| r.falsy()),
        None => true,
        Some(v) => v.falsy() || args.first().is_some_and(V::falsy),
    }
}

fn leaves_loop(body: &[S]) -> bool {
    fn leaves(body: &[S], all: &[S]) -> bool {
        body.iter().any(|s| match s {
            S::Break => true,
            S::Goto(n) => !all.iter().any(|s| matches!(s, S::Label(m) if m == n)),
            S::If(branches, other, _) => branches.iter().any(|(_, b)| leaves(b, all)) || other.as_deref().is_some_and(|b| leaves(b, all)),
            S::Do(b) => leaves(b, all),
            _ => false,
        })
    }
    leaves(body, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::ir;

    fn at_broadcast(source: &str) -> u32 {
        let body = ir::lower(&crate::parse_lua(source).unwrap());
        let flow = walk("r", None, vec![(0, "a.lua", &body[..])]);
        flow.entries[0].sites.iter().find(|s| &*s.name == "TriggerClientEvent").unwrap().facts.sender as u32
    }

    #[test]
    fn keeps_what_a_function_with_two_answers_proves() {
        let check = "local function isRateLimited(id)
                local limiter = Limiters[id]
                if not limiter then return false end
                if not limiter:consume(id) then return true end
                return false
            end
            RegisterNetEvent('a', function(text) TEST TriggerClientEvent('b', -1, text) end)";
        let test = |t: &str| at_broadcast(&check.replace("TEST", t));
        assert!(test("if isRateLimited(source) then return end") & TIME as u32 != 0);
        assert!(test("isRateLimited(source)") & TIME as u32 == 0);
    }

    #[test]
    fn a_limit_holds_for_a_chosen_value_but_not_for_a_sum() {
        let high = |value: &str| {
            let lua = format!("RegisterNetEvent('a', function(d) local n if d.x then n = d.a else n = d.b end if {value} > 5 then return end TriggerClientEvent(n) end)");
            let body = ir::lower(&crate::parse_lua(&lua).unwrap());
            let flow = walk("r", None, vec![(0, "a.lua", &body[..])]);
            let site = flow.entries[0].sites.iter().find(|s| &*s.name == "TriggerClientEvent").unwrap();
            site.args[0].client.iter().all(|(p, bits)| site.known(p, *bits) & HIGH != 0)
        };
        assert!(high("n") && high("tonumber(n)"));
        assert!(!high("d.a + d.b"));
    }

    #[test]
    fn follows_the_way_the_code_takes() {
        let known = |body: &str| at_broadcast(&format!("RegisterNetEvent('a', function(text) local p = ESX.GetPlayerFromId(source) {body} end)"));
        let has = |body: &str, bit: u16| known(body) & bit as u32 != 0;
        let send = "TriggerClientEvent('b', -1, text)";
        assert!(has(&format!("if IsPlayerAceAllowed(source, 'x') then goto ok end do return end ::ok:: {send}"), PERM));
        assert!(!has(&format!("if IsPlayerAceAllowed(source, 'x') then goto ok end ::ok:: {send}"), PERM));
        assert!(has("local L1 if IsPlayerAceAllowed(source, 'x') then L1 = TriggerClientEvent L1('b', -1, text) end", PERM));
        assert!(has(&format!("local m = p and p.getMoney() or 0 if m < 5 then return end {send}"), FUNDS));
        assert!(!has(&format!("local m = p and p.getMoney() or 0 if m > 5 then return end {send}"), FUNDS));
        assert!(has("if not IsPlayerAceAllowed(source, 'x') then return end TriggerLatentClientEvent('b', -1, 5000, text)", PERM));
        let waits = |body: &str| {
            let lua = format!("RegisterNetEvent('a', function() {body} {send} end)");
            let body = ir::lower(&crate::parse_lua(&lua).unwrap());
            let flow = walk("r", None, vec![(0, "a.lua", &body[..])]);
            flow.entries[0].sites.iter().find(|s| &*s.name == "TriggerClientEvent").unwrap().waits
        };
        assert_eq!(waits("if x then Wait(5) return end"), 0);
        assert_eq!(waits("if x then Wait(5) end"), 1);
    }

    #[test]
    fn a_check_of_every_element_holds_after_the_loop() {
        let code = |head: &str| {
            format!(
                "RegisterNetEvent('a', function(items)
                    {head} if items[i].count < 1 then return end end
                    for i = 1, #items do TriggerClientEvent('b', -1, items[i].count) end
                end)"
            )
        };
        let bounded = |head: &str| {
            let body = ir::lower(&crate::parse_lua(&code(head)).unwrap());
            let flow = walk("r", None, vec![(0, "a.lua", &body[..])]);
            let site = flow.entries[0].sites.iter().find(|s| &*s.name == "TriggerClientEvent").unwrap();
            site.facts.paths.iter().any(|(p, bits)| p.ends_with(".count") && bits & LOW != 0)
        };
        assert!(bounded("for i = 1, #items do"));
        assert!(!bounded("for i = 1, 5 do"));
    }

    #[test]
    fn a_call_keeps_the_place_it_was_made_from() {
        let far = format!("{} function one(n) TriggerEvent('b', n) end function two(n) TriggerEvent('c', n) end lib.callback.register('d', function() return 1 end)", " ".repeat(5_000));
        let files = ["RegisterNetEvent('a', function(x) local f = x and one or two f(x) pcall(one, two(x)) end)", &far, "local last = 1"];
        let bodies: Vec<_> = files.iter().map(|text| ir::lower(&crate::parse_lua(text).unwrap())).collect();
        let flow = walk("r", Some(false), bodies.iter().enumerate().map(|(i, body)| (i, "a.lua", &body[..])).collect());
        let places = flow.entries[0].sites.iter().flat_map(|s| s.calls.iter().copied().chain([(s.file, s.byte)]));
        assert_eq!(places.filter(|(file, byte)| *byte >= files[*file].len()).count(), 0);
        let reply = flow.entries[1].sites.iter().find(|s| &*s.name == "#reply").unwrap();
        assert_eq!((reply.file, reply.byte), (flow.entries[1].file, flow.entries[1].byte));
        assert!(flow.entries[0].sites.iter().any(|s| s.calls.len() == 1 && s.calls[0].0 == 0));
    }

    #[test]
    fn a_module_brings_its_functions_and_the_side_decides_the_branch() {
        let files = [
            ("server/main.lua", "local bank = require 'server.bank' RegisterNetEvent('pay', function(n) bank.pay(source, n) end)"),
            ("server/bank.lua", "require 'server.main' local bank = {} function bank.pay(id, n) ESX.GetPlayerFromId(id).addMoney(n) end return bank"),
            ("shared.lua", "if IsDuplicityVersion() then return end RegisterNetEvent('seen', function(n) load(n) end)"),
            ("both.lua", "if lib.context == 'client' then RegisterNetEvent('a', function() end) else RegisterNetEvent('b', function() end) end"),
        ];
        let bodies: Vec<_> = files.iter().map(|(_, text)| ir::lower(&crate::parse_lua(text).unwrap())).collect();
        let flow = walk("r", Some(false), files.iter().zip(&bodies).enumerate().map(|(i, ((path, _), body))| (i, *path, &body[..])).collect());
        assert_eq!(flow.entries.iter().map(|e| &*e.name).collect::<Vec<_>>(), ["pay", "b"]);
        let paid = flow.entries[0].sites.iter().find(|s| &*s.name == "addMoney").unwrap();
        assert_eq!((paid.file, paid.calls.len(), paid.args[0].client.len()), (1, 1, 1));
    }

    #[test]
    fn gives_up_on_code_that_calls_itself_too_often() {
        let mut source: String = (0..12).map(|i| format!("function f{i}(x) {} end\n", format!("f{}(x) ", i + 1).repeat(4))).collect();
        source += "RegisterNetEvent('a', function(x) f0(x) end)\nRegisterNetEvent('b', function(x) load(x) end)";
        let body = ir::lower(&crate::parse_lua(&source).unwrap());
        let flow = walk("r", None, vec![(0, "a.lua", &body[..])]);
        assert!(flow.cut.is_some());
        assert!(flow.entries[1].sites.iter().any(|s| &*s.name == "load"));
    }
}
