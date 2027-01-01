//! "Names are user input and could contain bad HTML!" (docs.fivem.net, loading screens)

use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    Argument, ArrayExpressionElement, ArrayPatternElement, ArrowFunctionBody, ArrowFunctionExpression, AssignmentExpression, AssignmentOperator, AssignmentTarget, BinaryOperator,
    BindingPattern, CallExpression, ChainElement, Expression, ForOfStatement, ForStatementLeft, Function, LogicalOperator, MemberExpression, MethodDefinition,
    ObjectPropertyKind, Program, PropertyKey, ReturnStatement, StringLiteral, VariableDeclarator,
};
use oxc_ast_visit::{Visit, walk};
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};
use regex::Regex;

use super::flow::{Entry, LISTED, Kind};
use super::sinks::lacking;
use super::{At, Hits, ext};
use crate::{Finding, Place, Severity};

const MAX: usize = 128 << 10;
/// oxc recurses without a limit, and an overflow ends the app. Measured with oxc 0.165.1: a release build reads the
/// nesting of the test below at 128 KB with a quarter of this; the system only reserves the rest.
const STACK_PER_BYTE: usize = if cfg!(debug_assertions) { 32 << 10 } else { 4 << 10 };
const DEPTH: usize = 8;
const STEPS: usize = 3_000_000;

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap()
}

pub static SCRIPT: LazyLock<Regex> = LazyLock::new(|| re(r"(?is)<!--.*?-->|<script\b([^>]*)>(.*?)</script"));
pub static NO_CODE: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\bsrc\s*=|\btype\s*=\s*.?(?:application/(?:ld\+)?json|text/(?:x-|html|template))"));
static V_HTML: LazyLock<Regex> = LazyLock::new(|| re(r#"\bv-html\s*=\s*(?:"([^"]*)"|'([^']*)')"#));
static BUNDLE: LazyLock<Regex> = LazyLock::new(|| re(r#"createElement\("link"\)\.relList|__vite__mapDeps|webpackJsonp|webpackChunk|__webpack_require__"#));
static BUILT_HTML: LazyLock<Regex> = LazyLock::new(|| re(r#"dangerouslySetInnerHTML:\{__html:[^"'`]|,\["innerHTML"\]"#));
static CLEANS: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)escap|sanit|purif|encode|striptags|striphtml|safe"));
static PLAYER: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)name|plate|message|^msg|author|sender|nick|reason|comment|advert"));
static TEXT: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)text|title|label|caption|desc|content|html|body|news|note|subject|^data$"));
static TECHNICAL: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)(?:item|job|class|icon|event|resource|action)_?name|icon|colou?r|class|style|position|image|^(?:.*_)?(?:id|key|type|kind|action|state|index|slot|min|max|count|total|amount|price|cost|money|cash|bank|balance|level|xp|time|timer|date|duration|length|ammo|ammomax|speed|fuel|gear|health|armor|percent|progress|width|height)$|[a-z]Id$")
});

fn severity(field: &str) -> Option<Severity> {
    match field {
        f if TECHNICAL.is_match(f) => None,
        f if PLAYER.is_match(f) || TEXT.is_match(f) => Some(Severity::Medium),
        _ => Some(Severity::Low),
    }
}

pub fn text(at: &At, out: &mut Vec<Finding>) {
    if !at.file.client {
        return;
    }
    let raw = |byte: usize| Finding { certain: false, ..at.finding("SEC-07", Severity::Low, byte, "sec07.raw") };
    match ext(&at.file.path).as_str() {
        "html" | "htm" => {
            for c in SCRIPT.captures_iter(at.source) {
                if let (Some(tag), Some(code)) = (c.get(1), c.get(2)) && !NO_CODE.is_match(tag.as_str()) {
                    script(at, code.as_str(), code.start(), out);
                }
            }
            let shown = |c: &regex::Captures| c.get(1).or(c.get(2)).is_some_and(|m| !m.as_str().trim().is_empty() && !CLEANS.is_match(m.as_str()));
            if let Some(c) = V_HTML.captures_iter(at.source).find(shown) {
                out.push(raw(c.get(0).unwrap().start()));
            }
        }
        "js" | "mjs" | "cjs" if built(at) => out.extend(BUILT_HTML.find(at.source).map(|m| raw(m.start()))),
        "js" | "mjs" | "cjs" => script(at, at.source, 0, out),
        _ => {}
    }
}

pub fn built(at: &At) -> bool {
    at.file.path.ends_with(".min.js") || at.source.len() / (at.source.lines().count() + 1) > 200 || BUNDLE.is_match(at.source)
}

fn script(at: &At, code: &str, from: usize, out: &mut Vec<Finding>) {
    if !["message", "uiEvent", "UiEvent", "UIEvent"].iter().any(|w| code.contains(w)) {
        return;
    }
    let hits = match read(code) {
        Ok(hits) => hits,
        Err(detail) => return out.push(Finding::unanalyzable(at.resource.into(), at.file.path.clone(), 0, detail)),
    };
    let mut lines = Vec::new();
    for (byte, hit) in hits {
        let Some(severity) = severity(&hit.field).map(|s| if hit.runs { Severity::High } else { s }) else { continue };
        let mut f = Finding { certain: false, ..at.finding("SEC-07", severity, from + byte as usize, if hit.runs { "sec07.eval" } else { "sec07.html" }) };
        if !lines.contains(&f.line) {
            lines.push(f.line);
            let line = |byte: usize| at.source.as_bytes()[..byte].iter().filter(|b| **b == b'\n').count() + 1;
            f.entry = hit.entry.map(|e| Place { file: at.file.path.clone(), line: line(from + e as usize) });
            out.push(f);
        }
    }
}

/// Any resource's page can call the callback (docs.fivem.net, NUI callbacks, strict mode off).
pub fn follow(e: &Entry, hits: &mut Hits) {
    if e.kind != Kind::Nui {
        return;
    }
    for s in e.sites.iter().filter(|s| !s.known) {
        let picks = |i: usize| s.args.get(i).is_some_and(|a| !a.glued && !lacking(s, a, LISTED).is_empty());
        match &*s.name {
            "load" | "loadstring" if picks(0) => hits.add("SEC-07", Severity::High, true, s, "sec07.load"),
            "TriggerServerEvent" | "TriggerLatentServerEvent" | "TriggerEvent" if picks(0) => hits.add("SEC-07", Severity::Medium, false, s, "sec07.relay"),
            "ExecuteCommand" if picks(0) => hits.add("SEC-07", Severity::Medium, false, s, "sec07.command"),
            _ => {}
        }
    }
}

struct Hit {
    field: Name,
    entry: Option<u32>,
    runs: bool,
}

type Name = Arc<str>;

fn read(code: &str) -> Result<Vec<(u32, Hit)>, String> {
    parsed(code, follow_messages)?
}

pub fn parsed<R: Send>(code: &str, f: impl FnOnce(&Program) -> R + Send) -> Result<R, String> {
    if code.len() > MAX {
        return Err(format!("script of {} KB exceeds {} KB", code.len() >> 10, MAX >> 10));
    }
    let stack = code.len() * STACK_PER_BYTE + (4 << 20);
    std::thread::scope(|s| match std::thread::Builder::new().stack_size(stack).spawn_scoped(s, || {
        let alloc = Allocator::default();
        let parsed = Parser::new(&alloc, code, SourceType::unambiguous().with_jsx(true)).parse();
        if parsed.fatal_error {
            return Err(parsed.diagnostics.into_iter().next().map_or("parse error".into(), |d| d.to_string()));
        }
        Ok(f(&parsed.program))
    }).map(|t| t.join()) {
        Ok(Ok(found)) => found,
        Ok(Err(_)) => Err("parser panicked".into()),
        Err(e) => Err(e.to_string()),
    })
}

fn follow_messages(program: &Program) -> Result<Vec<(u32, Hit)>, String> {
    let mut names = Names::default();
    names.visit_program(program);
    let mut page = Page { functions: names.0, scopes: vec![Scope::new()], ..Page::default() };
    for _ in 0..2 {
        page.done.clear();
        page.visit_program(program);
    }
    if page.steps >= STEPS {
        return Err("too many function calls to follow".into());
    }
    Ok(page.hits.into_iter().collect())
}

#[derive(Clone, Copy)]
enum Fun<'a> {
    Function(&'a Function<'a>),
    Arrow(&'a ArrowFunctionExpression<'a>),
}

#[derive(Default)]
struct Names<'a>(HashMap<String, Option<Fun<'a>>>);

impl<'a> Names<'a> {
    fn add(&mut self, name: &str, f: Fun<'a>) {
        self.0.entry(name.to_string()).and_modify(|old| *old = None).or_insert(Some(f));
    }

    fn value(&mut self, name: &str, e: &Expression<'a>) {
        match e.without_parentheses() {
            Expression::FunctionExpression(f) => self.add(name, Fun::Function(self.alloc(&**f))),
            Expression::ArrowFunctionExpression(f) => self.add(name, Fun::Arrow(self.alloc(&**f))),
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for Names<'a> {
    fn visit_function(&mut self, it: &Function<'a>, flags: oxc_syntax::scope::ScopeFlags) {
        if it.is_declaration() && let Some(id) = &it.id {
            self.add(&id.name, Fun::Function(self.alloc(it)));
        }
        walk::walk_function(self, it, flags);
    }

    fn visit_method_definition(&mut self, it: &MethodDefinition<'a>) {
        if let Some(name) = key(&it.key) {
            self.add(&name, Fun::Function(self.alloc(&*it.value)));
        }
        walk::walk_method_definition(self, it);
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        if let (BindingPattern::BindingIdentifier(id), Some(init)) = (&it.id, &it.init) {
            self.value(&id.name, init);
        }
        walk::walk_variable_declarator(self, it);
    }

    fn visit_object_property(&mut self, it: &oxc_ast::ast::ObjectProperty<'a>) {
        if let Some(name) = key(&it.key) {
            self.value(&name, &it.value);
        }
        walk::walk_object_property(self, it);
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        if let Some(name) = it.left.as_member_expression().and_then(last) {
            self.value(&name, &it.right);
        }
        walk::walk_assignment_expression(self, it);
    }
}

#[derive(Clone)]
struct From {
    field: Name,
    at: Option<u32>,
}

impl From {
    fn new(field: &str) -> From {
        From { field: field.into(), at: None }
    }
}

#[derive(Clone, Default)]
struct Val {
    from: Option<From>,
    html: bool,
    jq: bool,
    fields: Option<Rc<Vec<(String, Val)>>>,
}

impl Val {
    fn or(self, other: Val) -> Val {
        let from = match (self.from, other.from) {
            (Some(a), Some(b)) => Some(if severity(&b.field) > severity(&a.field) { b } else { a }),
            (a, b) => a.or(b),
        };
        let fields = if other.fields.is_some() && self.fields.is_some() { None } else { self.fields.or(other.fields) };
        Val { from, html: self.html || other.html, jq: self.jq || other.jq, fields }
    }

    fn plain(from: Option<From>) -> Val {
        Val { from, ..Val::default() }
    }

    fn field(&self, name: &str) -> Val {
        if let Some(fields) = &self.fields {
            return fields.iter().rev().find(|(n, _)| n == name).map(|(_, v)| v.clone()).unwrap_or_default();
        }
        Val::plain(self.from.as_ref().filter(|_| name != "length").map(|_| From::new(name)))
    }
}

type Scope = HashMap<String, Val>;

#[derive(Default)]
struct Page<'a> {
    functions: HashMap<String, Option<Fun<'a>>>,
    scopes: Vec<Scope>,
    returns: Vec<Val>,
    done: HashMap<(u32, Vec<Option<Name>>), Val>,
    depth: usize,
    steps: usize,
    entry: Option<u32>,
    hits: BTreeMap<u32, Hit>,
}

impl<'a> Page<'a> {
    fn sink(&mut self, byte: u32, v: &Val, runs: bool) {
        if let Some(From { field, at }) = v.from.clone() {
            let entry = self.entry;
            self.hits.entry(at.filter(|_| !runs).unwrap_or(byte)).or_insert(Hit { field, entry, runs });
        }
    }

    fn get(&self, key: &str) -> Option<Val> {
        let root = key.split('.').next().unwrap_or(key);
        if root == "this" {
            return self.scopes[0].get(key).cloned();
        }
        let scope = self.scopes.iter().rev().find(|s| s.contains_key(root) || s.contains_key(key))?;
        scope.get(key).cloned()
    }

    fn set(&mut self, key: &str, v: Val) {
        let root = key.split('.').next().unwrap_or(key);
        let at = if root == "this" { 0 } else { self.scopes.iter().rposition(|s| s.contains_key(root)).unwrap_or(0) };
        let own = at > 0 && at + 1 == self.scopes.len();
        let scope = &mut self.scopes[at];
        if own {
            let below = format!("{key}.");
            scope.retain(|k, _| !k.starts_with(&below));
            scope.insert(key.to_string(), v);
        } else {
            let old = scope.remove(key).unwrap_or_default();
            scope.insert(key.to_string(), old.or(v));
        }
    }

    fn bind(&mut self, p: &BindingPattern<'a>, v: Val) {
        match p {
            BindingPattern::BindingIdentifier(id) => {
                let first = self.scopes.len() == 1;
                let scope = self.scopes.last_mut().expect("the script's own scope stays");
                let old = scope.remove(id.name.as_str()).filter(|_| first);
                scope.insert(id.name.to_string(), old.map_or(v.clone(), |o| o.or(v)));
            }
            BindingPattern::ObjectPattern(o) => {
                for p in &o.properties {
                    let name = key(&p.key).unwrap_or_default();
                    self.bind(&p.value, v.field(&name));
                }
                if let Some(rest) = &o.rest {
                    self.bind(&rest.argument, v);
                }
            }
            BindingPattern::ArrayPattern(a) => {
                for e in a.elements.iter().filter_map(ArrayPatternElement::as_binding_pattern) {
                    self.bind(e, Val::plain(v.from.clone()));
                }
            }
            BindingPattern::AssignmentPattern(a) => {
                let or = self.eval(&a.right);
                self.bind(&a.left, v.or(or));
            }
        }
    }

    fn eval(&mut self, e: &Expression<'a>) -> Val {
        if self.steps >= STEPS {
            return Val::default();
        }
        self.steps += 1;
        match e {
            Expression::StringLiteral(s) => Val { html: text_of(s).trim_start().starts_with('<'), ..Val::default() },
            Expression::TemplateLiteral(t) => {
                let mut v = Val { html: t.quasis.first().is_some_and(|q| q.value.raw.trim_start().starts_with('<')), ..Val::default() };
                let tags = t.quasis.iter().any(|q| q.value.raw.contains('<'));
                for x in &t.expressions {
                    let from = self.eval(x).from.map(|f| From { at: f.at.or(tags.then(|| x.span().start)), ..f });
                    v = v.or(Val::plain(from));
                }
                v
            }
            Expression::Identifier(i) => self.get(&i.name).unwrap_or_default(),
            Expression::ParenthesizedExpression(p) => self.eval(&p.expression),
            Expression::AwaitExpression(a) => self.eval(&a.argument),
            Expression::CallExpression(c) => self.call(c),
            Expression::ChainExpression(c) => match &c.expression {
                ChainElement::CallExpression(c) => self.call(c),
                other => other.as_member_expression().map(|m| self.member(m)).unwrap_or_default(),
            },
            Expression::BinaryExpression(b) => {
                let (l, r) = (self.eval(&b.left), self.eval(&b.right));
                if b.operator != BinaryOperator::Addition {
                    return Val::default();
                }
                let added = r.from.map(|f| From { at: f.at.or(l.html.then(|| b.right.span().start)), ..f });
                Val { html: l.html, ..Val::plain(Val::plain(l.from).or(Val::plain(added)).from) }
            }
            Expression::LogicalExpression(l) => {
                let (a, b) = (self.eval(&l.left), self.eval(&l.right));
                if l.operator == LogicalOperator::And { b } else { a.or(b) }
            }
            Expression::ConditionalExpression(c) => {
                self.eval(&c.test);
                let a = self.eval(&c.consequent);
                a.or(self.eval(&c.alternate))
            }
            Expression::SequenceExpression(s) => s.expressions.iter().map(|e| self.eval(e)).last().unwrap_or_default(),
            Expression::AssignmentExpression(a) => self.assign(a),
            Expression::ArrayExpression(a) => {
                let list: Vec<Val> = a
                    .elements
                    .iter()
                    .filter_map(|e| if let ArrayExpressionElement::SpreadElement(s) = e { Some(&s.argument) } else { e.as_expression() })
                    .map(|e| self.eval(e))
                    .collect();
                Val::plain(list.into_iter().fold(Val::default(), Val::or).from)
            }
            Expression::ObjectExpression(o) => self.object(&o.properties),
            Expression::NewExpression(n) => {
                let args: Vec<Val> = n.arguments.iter().filter_map(Argument::as_expression).map(|a| self.eval(a)).collect();
                if matches!(&n.callee, Expression::Identifier(i) if i.name == "Function") && let Some(last) = args.last() {
                    self.sink(n.span.start, last, true);
                }
                Val::default()
            }
            Expression::ArrowFunctionExpression(f) => {
                self.run(Fun::Arrow(self.alloc(&**f)), &[], true);
                Val::default()
            }
            Expression::FunctionExpression(f) => {
                self.run(Fun::Function(self.alloc(&**f)), &[], true);
                Val::default()
            }
            _ => match e.as_member_expression() {
                Some(m) => self.member(m),
                None => {
                    walk::walk_expression(self, e);
                    Val::default()
                }
            },
        }
    }

    fn object(&mut self, properties: &[ObjectPropertyKind<'a>]) -> Val {
        let (mut fields, mut all, mut open) = (Vec::new(), Val::default(), false);
        for p in properties {
            match p {
                ObjectPropertyKind::ObjectProperty(p) => {
                    let v = self.eval(&p.value);
                    all = all.or(Val::plain(v.from.clone()));
                    match key(&p.key) {
                        Some(name) => {
                            if name == "__html" {
                                self.sink(p.span.start, &v, false);
                            }
                            fields.push((name, v));
                        }
                        None => open = true,
                    }
                }
                ObjectPropertyKind::MethodProperty(_) => open = true,
                ObjectPropertyKind::SpreadProperty(s) => {
                    all = all.or(self.eval(&s.argument));
                    open = true;
                }
            }
        }
        Val { fields: (!open).then(|| Rc::new(fields)), ..Val::plain(all.from) }
    }

    fn member(&mut self, m: &MemberExpression<'a>) -> Val {
        let base = self.eval(m.object());
        if let MemberExpression::ComputedMemberExpression(c) = m {
            self.eval(&c.expression);
        }
        if let Some(v) = path(m).and_then(|p| self.get(&p)) {
            return v;
        }
        match last(m) {
            Some(name) => base.field(&name),
            None => Val::plain(base.from),
        }
    }

    fn assign(&mut self, a: &AssignmentExpression<'a>) -> Val {
        let target = a.left.as_member_expression();
        let name = match &a.left {
            AssignmentTarget::AssignmentTargetIdentifier(i) => i.name.to_string(),
            _ => target.and_then(last).unwrap_or_default(),
        };
        if name == "onmessage" {
            self.listen(&a.right, a.span.start);
            return Val::default();
        }
        let mut v = self.eval(&a.right);
        if let Some(m) = target {
            self.eval(m.object());
            if matches!(&*name, "innerHTML" | "outerHTML" | "srcdoc") {
                self.sink(a.span.start, &v, false);
                return v;
            }
        }
        let key = target.map_or(Some(name).filter(|n| !n.is_empty()), path);
        if let Some(key) = key {
            if a.operator != AssignmentOperator::Assign {
                v = self.get(&key).unwrap_or_default().or(v);
            }
            self.set(&key, v.clone());
        }
        v
    }

    fn listen(&mut self, handler: &Expression<'a>, byte: u32) {
        let Some(f) = self.function(handler) else {
            self.eval(handler);
            return;
        };
        let before = self.entry.replace(byte);
        self.run(f, &[Val::plain(Some(From::new("data")))], true);
        self.entry = before;
    }

    fn function(&self, e: &Expression<'a>) -> Option<Fun<'a>> {
        match e.without_parentheses() {
            Expression::ArrowFunctionExpression(f) => Some(Fun::Arrow(self.alloc(&**f))),
            Expression::FunctionExpression(f) => Some(Fun::Function(self.alloc(&**f))),
            Expression::Identifier(i) => *self.functions.get(i.name.as_str())?,
            Expression::CallExpression(c) => {
                let m = c.callee.as_member_expression()?;
                if last(m)? == "bind" { self.function(m.object()) } else { None }
            }
            e => *self.functions.get(&last(e.as_member_expression()?)?)?,
        }
    }

    fn call(&mut self, c: &CallExpression<'a>) -> Val {
        let member = c.callee.without_parentheses().as_member_expression();
        let own = |page: &Self, n: &str| page.functions.contains_key(n) || page.scopes[0].contains_key(n);
        let (recv, name) = match (&c.callee, member) {
            (_, Some(m)) => (self.eval(m.object()), last(m).unwrap_or_default()),
            (Expression::Identifier(i), _) => (Val::default(), i.name.to_string()),
            (other, _) => (self.eval(other), String::new()),
        };
        let method = member.is_some();
        let arg = |i: usize| c.arguments.get(i).and_then(Argument::as_expression);
        let word = |i: usize| match arg(i) {
            Some(Expression::StringLiteral(s)) => text_of(s).to_string(),
            _ => String::new(),
        };
        if matches!(&*name, "addEventListener" | "on") && word(0) == "message" && let Some(f) = c.arguments.last().and_then(Argument::as_expression).filter(|_| c.arguments.len() == 2).or(arg(1)) {
            self.listen(f, c.span.start);
            return recv;
        }
        if name.to_ascii_lowercase().contains("nuievent") && let Some(f) = arg(1) {
            self.listen(f, c.span.start);
            return Val::default();
        }
        let (mut args, mut made) = (Vec::<Val>::new(), Val::default());
        for a in &c.arguments {
            let element = Val::plain(args.first().filter(|_| name == "each").unwrap_or(&recv).from.clone());
            let given = match &*name {
                "forEach" | "map" | "flatMap" | "filter" | "find" | "some" | "every" | "sort" => vec![element],
                "each" | "reduce" => vec![Val::default(), element],
                _ => Vec::new(),
            };
            args.push(match a {
                Argument::SpreadElement(s) => self.eval(&s.argument),
                a => {
                    let e = a.to_expression();
                    let named = !given.is_empty() && matches!(e, Expression::Identifier(_));
                    match self.function(e).filter(|_| e.is_function() || named) {
                        Some(f) => {
                            let v = self.run(f, &given, e.is_function());
                            made = made.or(v);
                            Val::default()
                        }
                        None => self.eval(e),
                    }
                }
            });
        }
        let first = args.first().cloned().unwrap_or_default();
        let document = member.is_some_and(|m| matches!(m.object(), Expression::Identifier(i) if i.name == "document"));
        let byte = c.span.start;
        match &*name {
            "insertAdjacentHTML" => self.sink(byte, args.get(1).unwrap_or(&first), false),
            "write" | "writeln" if document => self.sink(byte, &first, false),
            "eval" if !method => self.sink(byte, &first, true),
            "$" | "jQuery" if !method && !own(self, &name) => {
                if first.html {
                    self.sink(byte, &first, false);
                }
                return Val { jq: true, ..Val::default() };
            }
            "html" | "append" | "prepend" | "after" | "before" | "replaceWith" if recv.jq => {
                args.iter().filter(|a| !a.jq).for_each(|a| self.sink(byte, a, false));
                return recv;
            }
            "push" | "unshift" | "add" => {
                let v = args.into_iter().fold(Val::default(), Val::or);
                if let (Some(from), Some(m)) = (v.from, member) && let Some(key) = target(m.object()) {
                    self.set(&key, Val::plain(Some(from)));
                }
                return Val::default();
            }
            _ => {}
        }
        if CLEANS.is_match(&name) {
            return Val::default();
        }
        let mine = !method || member.is_some_and(|m| matches!(m.object(), Expression::ThisExpression(_) | Expression::Identifier(_)) && recv.from.is_none() && !recv.jq);
        if mine && let Some(Some(f)) = self.functions.get(&name).copied() {
            return self.run(f, &args, false);
        }
        let through = match (&*name, method) {
            ("String" | "structuredClone" | "decodeURIComponent", false) => true,
            ("parse" | "stringify" | "values" | "entries" | "keys" | "assign" | "from" | "resolve", true) => recv.from.is_none(),
            _ => false,
        };
        if through {
            return Val::plain(args.into_iter().fold(Val::default(), Val::or).from);
        }
        match &*name {
            _ if recv.jq => Val { jq: !matches!(&*name, "text" | "val" | "attr" | "data" | "css" | "width" | "height"), ..Val::default() },
            "map" | "flatMap" | "reduce" => made,
            "concat" => Val { html: recv.html, ..Val::plain(recv.or(args.into_iter().fold(Val::default(), Val::or)).from) },
            "replace" | "replaceAll" if cuts_tags(arg(0)) => Val::default(),
            "forEach" | "some" | "every" | "includes" | "indexOf" | "startsWith" | "endsWith" | "toFixed" | "toLocaleString" | "charCodeAt" | "test" | "getTime" | "has" => Val::default(),
            _ => Val { html: recv.html, ..Val::plain(recv.from) },
        }
    }

    fn run(&mut self, f: Fun<'a>, args: &[Val], here: bool) -> Val {
        let (start, params) = match f {
            Fun::Function(f) => (f.span.start, &f.params),
            Fun::Arrow(f) => (f.span.start, &f.params),
        };
        let key = (start, args.iter().map(|a| a.from.as_ref().map(|f| f.field.clone())).collect::<Vec<_>>());
        if let Some(v) = self.done.get(&key).filter(|_| !here) {
            return v.clone();
        }
        if self.depth >= DEPTH {
            return Val::default();
        }
        self.done.insert(key.clone(), Val::default());
        let outer = (!here).then(|| self.scopes.split_off(1));
        let returns = std::mem::take(&mut self.returns);
        self.depth += 1;
        self.scopes.push(Scope::new());
        for (i, p) in params.items.iter().enumerate() {
            let mut v = args.get(i).cloned().unwrap_or_default();
            if let Some(or) = &p.initializer {
                v = v.or(self.eval(or));
            }
            self.bind(&p.pattern, v);
        }
        match f {
            Fun::Function(f) => f.body.iter().for_each(|b| self.visit_function_body(b)),
            Fun::Arrow(f) => match &f.body {
                ArrowFunctionBody::FunctionBody(b) => self.visit_function_body(b),
                b => {
                    let v = b.as_expression().map(|e| self.eval(e)).unwrap_or_default();
                    self.returns.push(v);
                }
            },
        }
        self.scopes.pop();
        self.depth -= 1;
        let v = std::mem::replace(&mut self.returns, returns).into_iter().fold(Val::default(), Val::or);
        if let Some(outer) = outer {
            self.scopes.extend(outer);
        }
        self.done.insert(key, v.clone());
        v
    }
}

impl<'a> Visit<'a> for Page<'a> {
    fn visit_expression(&mut self, it: &Expression<'a>) {
        self.eval(it);
    }

    fn visit_function(&mut self, it: &Function<'a>, _: oxc_syntax::scope::ScopeFlags) {
        self.run(Fun::Function(self.alloc(it)), &[], true);
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        let v = it.init.as_ref().map(|e| self.eval(e)).unwrap_or_default();
        self.bind(&it.id, v);
    }

    fn visit_return_statement(&mut self, it: &ReturnStatement<'a>) {
        let v = it.argument.as_ref().map(|e| self.eval(e)).unwrap_or_default();
        self.returns.push(v);
    }

    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) {
        let list = self.eval(&it.right);
        if let ForStatementLeft::VariableDeclaration(d) = &it.left {
            d.declarations.iter().for_each(|d| self.bind(&d.id, Val::plain(list.from.clone())));
        }
        self.visit_statement(&it.body);
    }
}

pub fn key(k: &PropertyKey) -> Option<String> {
    k.static_name()?.as_str().map(Into::into)
}

pub fn last(m: &MemberExpression) -> Option<String> {
    m.static_property_name()?.as_str().map(Into::into)
}

pub fn text_of<'a>(s: &StringLiteral<'a>) -> &'a str {
    s.value.as_str().unwrap_or_default()
}

fn path(m: &MemberExpression) -> Option<String> {
    let mut names = vec![last(m)?];
    let mut object = m.object();
    loop {
        match object {
            Expression::Identifier(i) => names.push(i.name.to_string()),
            Expression::ThisExpression(_) => names.push("this".into()),
            _ => {
                let m = object.as_member_expression().filter(|_| names.len() < 4)?;
                names.push(last(m)?);
                object = m.object();
                continue;
            }
        }
        names.reverse();
        return Some(names.join("."));
    }
}

fn target(e: &Expression) -> Option<String> {
    match e {
        Expression::Identifier(i) => Some(i.name.to_string()),
        e => path(e.as_member_expression()?),
    }
}

fn cuts_tags(e: Option<&Expression>) -> bool {
    match e {
        Some(Expression::RegExpLiteral(r)) => r.regex.pattern.text.contains('<'),
        Some(Expression::StringLiteral(s)) => text_of(s).contains('<'),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(code: &str) -> Vec<String> {
        read(code).unwrap().into_iter().map(|(_, h)| h.field.to_string()).collect()
    }

    fn on(body: &str) -> Vec<String> {
        shown(&format!("const box = document.getElementById('x');\nwindow.addEventListener('message', (event) => {{ const data = event.data; {body} }});"))
    }

    #[test]
    fn follows_message_data_to_html() {
        assert_eq!(on("box.innerHTML = data.title;"), ["title"]);
        assert_eq!(on("const { title: t = '' } = data; box.innerHTML += `<b>${t}</b>`;"), ["title"]);
        assert_eq!(on("box.innerHTML = data.players.map((p) => '<li>' + p.name).join('');"), ["name"]);
        assert_eq!(on("[...data.players].sort((a, b) => a.id - b.id).forEach((p) => { $('#x').append(`<li>${p.name}</li>`) });"), ["name"]);
        assert_eq!(on("for (const p of data.players) box.insertAdjacentHTML('beforeend', p.name);"), ["name"]);
        assert_eq!(on("let h = ''; data.list.forEach(p => { h += p.plate }); $('#x').html(h);"), ["plate"]);
        assert_eq!(on("const rows = []; data.list.forEach(p => rows.push(p.plate)); box.innerHTML = rows.join('');"), ["plate"]);
        assert_eq!(on("$(`<p>${data.text}</p>`).appendTo('#x');"), ["text"]);
        assert_eq!(on("$.each(data.rows, (i, row) => { $('#x').append('<p>' + row.reason) });"), ["reason"]);
        assert_eq!(on("eval(data.code);"), ["code"]);
        assert_eq!(shown("function show({ text }) { a.innerHTML = text }\nwindow.onmessage = function (e) { show(e.data) }"), ["text"]);
        assert_eq!(
            shown("class App { constructor() { window.addEventListener('message', this.on.bind(this)) } on(e) { this.list = e.data.list; } draw() { a.innerHTML = this.list[0].name } }"),
            ["name"]
        );
        assert_eq!(shown("let last; function draw() { a.innerHTML = last }\nuseNuiEvent('show', (d) => { last = d.text })"), ["text"]);
    }

    #[test]
    fn stays_quiet_on_harmless_output() {
        for body in [
            "box.innerHTML = '';",
            "box.textContent = data.text; $('#x').text(data.text);",
            "box.innerHTML = escapeHtml(data.text);",
            "data.text = escapeHtml(data.text); box.innerHTML = data.text;",
            "box.innerHTML = data.text.replace(/</g, '&lt;').replace(/~r~/g, '<span class=\"red\">');",
            "box.innerHTML = Number(data.money) + data.count * 2 + data.list.length + data.x.toFixed(2);",
            "box.append(data.text);",
            "$(`#${data.id}`).show();",
            "box.innerHTML = icons[data.name];",
            "box.innerHTML = data.open ? '<b>on</b>' : '<b>off</b>';",
            "const item = { id: 1, text: data.text }; box.innerHTML = item.id;",
        ] {
            assert_eq!(on(body), [""; 0], "{body}");
        }
        assert_eq!(shown("const $ = (id) => document.getElementById(id);\nwindow.addEventListener('message', (e) => { $('<x>' + e.data.id).append(e.data.text) })"), [""; 0]);
        assert_eq!(shown("const text = '<b>';\nfunction show() { a.innerHTML = text }\nwindow.onmessage = (e) => { const text = e.data.text; show() }"), [""; 0]);
    }

    #[test]
    fn reports_a_script_that_never_ends() {
        let calls: String = (0..3000).map(|i| format!("f({{a{i}: 1}}, e.data.a{i});")).collect();
        let sums = "1+".repeat(2000);
        assert!(read(&format!("function f(a, b) {{ return {sums}1 }}\nonmessage = (e) => {{ {calls} }}")).is_err_and(|e| e.contains("too many")));
    }

    /// Re-run after an oxc update: an overflow aborts the test binary.
    #[test]
    fn nesting_fits_the_stack() {
        let shapes = [
            ("(", "a", ")"), ("[", "a", "]"), ("{", "", "}"), ("!", "a", ""), ("a+", "b", ""), ("a.", "b", ""), ("f(", "a", ")"), ("(a=>", "b", ")"), ("({a:", "1", "})"),
            ("`${", "a", "}`"), ("if(a)", "b", ""), ("if(a){}else ", "b", ""), ("for(;;)", "b", ""), ("a?b:", "c", ""), ("a=", "b", ""), ("function f(){", "", "}"),
            ("class A{x=", "1", "}"), ("new ", "a", ""), ("<a>", "b", "</a>"), ("a??", "b", ""), ("(function(){", "", "})()"), ("a?.", "b", ""), ("a:", "b", ""),
        ];
        let size = if cfg!(debug_assertions) { 8 << 10 } else { MAX - 64 };
        for (open, middle, close) in shapes {
            let n = size / (open.len() + close.len());
            let code = format!("{}{middle}{}", open.repeat(n), close.repeat(n));
            let _ = read(&code);
            let _ = parsed(&code, |program| super::super::js::follow(program, true, false));
        }
    }
}
