use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use full_moon::ast::{
    Assignment, Ast, BinOp, Call, Expression, FunctionArgs, FunctionBody, FunctionCall, FunctionDeclaration, GenericFor, If, Index, LastStmt,
    LocalAssignment, LocalFunction, NumericFor, Prefix, Repeat, Suffix, UnOp, Var, VarExpression, While,
};
use super::ir::start;
use full_moon::tokenizer::{Position, TokenReference, TokenType};
use full_moon::visitors::{Visit, Visitor};
use regex::Regex;

use crate::manifest::literal;

const OBFUSCATED: usize = 32;
const BLOB: usize = 256;

pub struct Site {
    pub callee: String,
    pub args: Vec<Arg>,
    pub byte: usize,
}

impl Site {
    pub fn method(&self) -> &str {
        self.callee.rsplit('.').next().unwrap_or_default()
    }

    pub fn literal(&self, i: usize) -> Option<&str> {
        self.args.get(i)?.literal.as_deref()
    }
}

#[derive(Default)]
pub struct Arg {
    pub literal: Option<String>,
    pub glued: Option<bool>,
    pub file: bool,
    pub obfuscated: bool,
}

pub struct StateKey {
    pub key: String,
    pub write: bool,
    pub byte: usize,
}

pub struct Loop {
    pub forever: bool,
    pub exits: bool,
    pub each: bool,
    pub fixed: bool,
    pub waits: Vec<Option<f64>>,
    pub calls: Vec<(usize, bool)>,
    pub byte: usize,
}

impl Loop {
    pub fn every_tick(&self, ms: f64) -> bool {
        !self.waits.is_empty() && self.waits.iter().all(|w| w.is_some_and(|w| w < ms))
    }

    pub fn endless(&self) -> bool {
        self.forever && !self.exits
    }
}

pub struct File {
    pub sites: Vec<Site>,
    pub loops: Vec<Loop>,
    pub states: Vec<StateKey>,
    pub obfuscated: Option<usize>,
    pub blob: Option<usize>,
    pub locals: HashSet<String>,
    pub functions: HashSet<String>,
    pub never: Vec<usize>,
}

impl File {
    pub fn read(ast: &Ast, server: bool, client: bool) -> File {
        let mut flow = Flow { server, client, ..Flow::default() };
        ast.nodes().visit(&mut flow);
        let Flow { sites, loops, states, obfuscated, blob, locals, functions, never, .. } = flow;
        File { sites, loops, states, obfuscated, blob, locals, functions, never }
    }
}

pub fn ends(callee: &str, name: &str) -> bool {
    callee.strip_suffix(name).is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

#[derive(Default)]
struct Flow {
    server: bool,
    client: bool,
    names: HashSet<String>,
    glued: HashMap<String, bool>,
    consts: HashSet<String>,
    files: HashSet<String>,
    locals: HashSet<String>,
    functions: HashSet<String>,
    targets: HashSet<usize>,
    sites: Vec<Site>,
    states: Vec<StateKey>,
    obfuscated: Option<usize>,
    blob: Option<usize>,
    loops: Vec<Loop>,
    open: Vec<Option<(usize, usize, usize)>>,
    ifs: usize,
    never: Vec<usize>,
    calls: usize,
}

const CALLS: usize = 30;

fn never(node: &Expression) -> bool {
    let Expression::BinaryOperator { lhs, binop: BinOp::TwoEqual(_), rhs } = node else { return false };
    let Expression::UnaryOperator { unop: UnOp::Not(_), expression } = &**lhs else { return false };
    let asked = expression.to_string().to_ascii_lowercase();
    matches!(&**rhs, Expression::String(_) | Expression::Number(_)) && ["group", "job", "grade", "admin", "perm", "rank"].iter().any(|k| asked.contains(k))
}

impl Visitor for Flow {
    fn visit_local_assignment(&mut self, node: &LocalAssignment) {
        for (i, name) in node.names().iter().enumerate() {
            let name = name.token().to_string();
            let value = node.expressions().iter().nth(i);
            if !value.is_some_and(|v| matches!(v, Expression::Var(Var::Name(g)) if g.token().to_string() == name)) {
                self.locals.insert(name.clone());
            }
            if let Some(value) = value {
                self.bind(&name, value);
            }
        }
    }

    fn visit_local_function(&mut self, node: &LocalFunction) {
        self.locals.insert(node.name().token().to_string());
        self.functions.insert(node.name().token().to_string());
    }

    fn visit_function_declaration(&mut self, node: &FunctionDeclaration) {
        let name = node.name();
        if let Some(last) = name.method_name().or_else(|| name.names().iter().last()) {
            self.functions.insert(last.token().to_string());
        }
    }

    fn visit_assignment(&mut self, node: &Assignment) {
        for (var, value) in node.variables().iter().zip(node.expressions().iter()) {
            match var {
                Var::Name(name) => self.bind(&name.token().to_string(), value),
                _ => {
                    self.targets.extend(start(var).map(|p| p.bytes()));
                }
            }
        }
    }

    fn visit_function_call_end(&mut self, _: &FunctionCall) {
        self.calls -= 1;
    }

    fn visit_function_call(&mut self, call: &FunctionCall) {
        self.calls += 1;
        let sites = self.chain(call);
        for site in &sites {
            // docs.fivem.net, State Bags: the third argument of `set` replicates a client's write.
            let key = site.literal(0).map(str::to_string);
            if let Some(key) = key.filter(|_| ends(&site.callee, "state.set") && self.client && site.literal(2) == Some("true")) {
                self.states.push(StateKey { key, write: true, byte: site.byte });
            } else if let Some(key) = site.literal(0).filter(|_| self.server && site.callee == "AddStateBagChangeHandler") {
                self.states.push(StateKey { key: key.to_string(), write: false, byte: site.byte });
            }
        }
        self.in_loops(&sites);
        self.sites.extend(sites);
    }

    fn visit_function_body(&mut self, _: &FunctionBody) {
        self.open.push(None);
    }

    fn visit_function_body_end(&mut self, _: &FunctionBody) {
        self.open.pop();
    }

    fn visit_numeric_for(&mut self, node: &NumericFor) {
        let fixed = [node.start(), node.end()].iter().all(|e| matches!(e, Expression::Number(_)));
        self.enter(false, Some(fixed), start(node), start(node.do_token()));
    }

    fn visit_numeric_for_end(&mut self, _: &NumericFor) {
        self.open.pop();
    }

    fn visit_generic_for(&mut self, node: &GenericFor) {
        let fixed = node.expressions().iter().next().and_then(|e| match e {
            Expression::FunctionCall(call) => simple(call),
            _ => None,
        });
        let fixed = fixed.is_some_and(|(c, args)| matches!(c.as_str(), "ipairs" | "pairs") && matches!(args[..], [Expression::TableConstructor(_)]));
        self.enter(false, Some(fixed), start(node), start(node.do_token()));
    }

    fn visit_generic_for_end(&mut self, _: &GenericFor) {
        self.open.pop();
    }

    fn visit_while_end(&mut self, _: &While) {
        self.open.pop();
    }

    fn visit_repeat_end(&mut self, _: &Repeat) {
        self.open.pop();
    }

    fn visit_if_end(&mut self, _: &If) {
        self.ifs -= 1;
    }

    fn visit_last_stmt(&mut self, node: &LastStmt) {
        let open: Vec<usize> = self.open.iter().rev().map_while(|o| o.map(|(i, _, _)| i)).collect();
        let ended = match node {
            LastStmt::Break(_) => &open[..open.len().min(1)],
            LastStmt::Return(_) => &open[..],
            _ => &[],
        };
        for &i in ended {
            self.loops[i].exits = true;
        }
    }

    fn visit_expression(&mut self, expr: &Expression) {
        if self.server && never(expr) {
            self.never.extend(start(expr).map(|p| p.bytes()));
        }
        if let Expression::String(token) = expr {
            self.literal_kind(token);
        }
    }

    fn visit_var_expression(&mut self, var: &VarExpression) {
        let Prefix::Name(prefix) = var.prefix() else { return };
        let prefix = prefix.token().to_string();
        let mut suffixes = var.suffixes();
        if self.server
            && !start(var).is_some_and(|p| self.targets.contains(&p.bytes()))
            && matches!(prefix.as_str(), "Player" | "Entity")
            && matches!(suffixes.next(), Some(Suffix::Call(_)))
            && matches!(suffixes.next(), Some(Suffix::Index(Index::Dot { name, .. })) if name.token().to_string() == "state")
            && let Some(key) = suffixes.next().and_then(index_name)
        {
            let byte = start(var).map_or(0, |p| p.bytes());
            self.states.push(StateKey { key, write: false, byte });
        }
    }

    fn visit_if(&mut self, _: &If) {
        self.ifs += 1;
    }

    fn visit_while(&mut self, node: &While) {
        let forever = is_symbol(node.condition(), "true") || matches!(node.condition(), Expression::Number(_));
        self.enter(forever, None, start(node), start(node));
    }

    fn visit_repeat(&mut self, node: &Repeat) {
        let forever = is_symbol(node.until(), "false") || is_symbol(node.until(), "nil");
        self.enter(forever, None, start(node), start(node));
    }
}

impl Flow {
    fn enter(&mut self, forever: bool, each: Option<bool>, start: Option<Position>, turn: Option<Position>) {
        let byte = start.map_or(0, |p| p.bytes());
        self.open.push(Some((self.loops.len(), turn.map_or(byte, |p| p.bytes()), self.ifs)));
        let (each, fixed) = (each.is_some(), each == Some(true));
        self.loops.push(Loop { forever, exits: false, each, fixed, waits: Vec::new(), calls: Vec::new(), byte });
    }

    fn in_loops(&mut self, sites: &[Site]) {
        let first = self.sites.len();
        for (n, site) in sites.iter().enumerate() {
            let open: Vec<_> = self.open.iter().rev().map_while(|o| *o).filter(|(_, turn, _)| site.byte >= *turn).collect();
            if let Some((inner, _, _)) = open.first()
                && matches!(site.callee.as_str(), "Wait" | "Citizen.Wait")
            {
                // `Wait()` waits for the next tick, like `Wait(0)`.
                self.loops[*inner].waits.push(if site.args.is_empty() { Some(0.0) } else { site.literal(0).and_then(|ms| ms.parse().ok()) });
            }
            for (i, _, ifs) in open {
                self.loops[i].calls.push((first + n, self.ifs > ifs));
            }
        }
    }

    fn bind(&mut self, name: &str, value: &Expression) {
        if self.picked(value) {
            self.names.insert(name.into());
        }
        if self.constant(value) {
            self.consts.insert(name.into());
        } else {
            self.consts.remove(name);
        }
        if let Some(glued) = self.glue(value) {
            self.glued.insert(name.into(), glued);
        }
        if self.loads_file(value) {
            self.files.insert(name.into());
        }
    }

    fn chain(&self, call: &FunctionCall) -> Vec<Site> {
        let byte = start(call).map_or(0, |p| p.bytes());
        let mut path = vec![match call.prefix() {
            Prefix::Name(name) => name.token().to_string(),
            _ => "?".to_string(),
        }];
        let mut sites = Vec::new();
        for suffix in call.suffixes() {
            let args = match suffix {
                Suffix::Index(_) => {
                    path.push(index_name(suffix).unwrap_or_else(|| "?".into()));
                    continue;
                }
                Suffix::Call(Call::AnonymousCall(args)) => &**args,
                Suffix::Call(Call::MethodCall(method)) => {
                    path.push(method.name().token().to_string());
                    method.args()
                }
                _ => {
                    path.push("?".into());
                    continue;
                }
            };
            sites.push(Site { callee: path.join("."), args: self.args(args), byte });
            path = vec!["?".into()];
        }
        sites
    }

    fn args(&self, args: &FunctionArgs) -> Vec<Arg> {
        match args {
            FunctionArgs::Parentheses { arguments, .. } => arguments.iter().map(|e| if self.calls > CALLS { Arg::default() } else { self.arg(e) }).collect(),
            FunctionArgs::String(token) => vec![Arg { literal: literal(token), ..Arg::default() }],
            _ => vec![Arg::default()],
        }
    }

    fn arg(&self, e: &Expression) -> Arg {
        let literal = match e {
            Expression::String(token) => literal(token),
            Expression::Symbol(token) | Expression::Number(token) => Some(token.token().to_string()),
            Expression::UnaryOperator { unop: UnOp::Minus(_), expression } => match &**expression {
                Expression::Number(token) => Some(format!("-{}", token.token())),
                _ => None,
            },
            _ => None,
        };
        Arg {
            literal,
            glued: self.glue(e),
            file: self.loads_file(e),
            obfuscated: obfuscated(e),
        }
    }

    fn constant(&self, e: &Expression) -> bool {
        match e {
            Expression::String(_) | Expression::Number(_) => true,
            Expression::Var(Var::Name(name)) => self.consts.contains(&name.token().to_string()),
            Expression::BinaryOperator { lhs, binop: BinOp::TwoDots(_), rhs } => self.constant(lhs) && self.constant(rhs),
            Expression::Parentheses { expression, .. } => self.constant(expression),
            _ => false,
        }
    }

    fn picked(&self, e: &Expression) -> bool {
        match e {
            Expression::BinaryOperator { lhs, binop, rhs } if !comparison(binop) => self.picked(lhs) || self.picked(rhs),
            Expression::Parentheses { expression, .. } => self.picked(expression),
            Expression::Var(Var::Name(name)) => self.names.contains(&name.token().to_string()),
            Expression::FunctionCall(call) => match simple(call) {
                Some((callee, _)) if callee == "GetPlayerName" => true,
                Some((callee, args)) if callee == "tostring" => args.iter().any(|a| self.picked(a)),
                _ => false,
            },
            _ => false,
        }
    }

    fn glue(&self, e: &Expression) -> Option<bool> {
        match e {
            Expression::BinaryOperator { binop: BinOp::TwoDots(_), .. } => {
                let mut parts = Vec::new();
                concat_parts(e, &mut parts);
                let before = |i: usize| match parts.get(i.wrapping_sub(1)) {
                    Some(Expression::String(s)) => literal(s).is_some_and(|text| wants_value(&text)),
                    _ => false,
                };
                self.glued_parts(parts.iter().enumerate().map(|(i, p)| (*p, before(i))))
            }
            Expression::Parentheses { expression, .. } => self.glue(expression),
            Expression::Var(Var::Name(name)) => self.glued.get(&name.token().to_string()).copied(),
            Expression::FunctionCall(call) => {
                let callee = last_callee(call);
                let from = usize::from(callee == "string.format");
                let args = match call.suffixes().last()? {
                    Suffix::Call(Call::AnonymousCall(args)) => &**args,
                    Suffix::Call(Call::MethodCall(method)) => method.args(),
                    _ => return None,
                };
                let FunctionArgs::Parentheses { arguments, .. } = args else { return None };
                if callee != "string.format" && !callee.ends_with(".format") {
                    return None;
                }
                let pattern = match call.prefix() {
                    Prefix::Expression(e) if from == 0 => inner(e),
                    _ => arguments.iter().next()?,
                };
                let pattern = if let Expression::String(s) = pattern { literal(s).unwrap_or_default() } else { String::new() };
                let pattern = pattern.replace("%%", "%");
                let places: Vec<&str> = pattern.split("%s").collect();
                let before = |i: usize| i + 1 < places.len() && wants_value(places[i]);
                self.glued_parts(arguments.iter().skip(from).enumerate().map(|(i, a)| (a, before(i))))
            }
            _ => None,
        }
    }

    fn glued_parts<'e>(&self, parts: impl Iterator<Item = (&'e Expression, bool)>) -> Option<bool> {
        parts
            .filter(|(p, _)| !self.constant(p))
            .filter_map(|(p, value)| if self.picked(p) { Some(true) } else { self.glue(p).or(value.then_some(false)) })
            .reduce(|a, b| a || b)
    }

    fn loads_file(&self, e: &Expression) -> bool {
        match e {
            Expression::Var(Var::Name(name)) => self.files.contains(&name.token().to_string()),
            Expression::Parentheses { expression, .. } => self.loads_file(expression),
            Expression::FunctionCall(call) => simple(call).is_some_and(|(c, _)| c == "LoadResourceFile"),
            _ => false,
        }
    }

    fn literal_kind(&mut self, token: &TokenReference) {
        let TokenType::StringLiteral { literal: raw, .. } = token.token().token_type() else { return };
        let byte = token.token().start_position().bytes();
        if self.obfuscated.is_none() && escapes(raw) >= OBFUSCATED {
            self.obfuscated = Some(byte);
        }
        let blob = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '/' | '=');
        if self.blob.is_none() && raw.len() >= BLOB && raw.chars().all(blob) && (raw.len() >= 2 * BLOB || super::sec04::packed(raw)) {
            self.blob = Some(byte);
        }
    }

}

fn inner(e: &Expression) -> &Expression {
    if let Expression::Parentheses { expression, .. } = e { inner(expression) } else { e }
}

/// Whether the next thing in this query is a value and not the name of a table, a column or a list of placeholders.
fn wants_value(text: &str) -> bool {
    static VALUE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)(?:['"]%?|[=<>]|\blike|\bvalues\s*\()\s*$"#).unwrap());
    VALUE.is_match(text)
}

fn last_callee(call: &FunctionCall) -> String {
    let mut path = vec![if let Prefix::Name(name) = call.prefix() { name.token().to_string() } else { "?".to_string() }];
    let mut suffixes = call.suffixes().peekable();
    while let Some(suffix) = suffixes.next() {
        match suffix {
            Suffix::Call(Call::MethodCall(method)) => path.push(method.name().token().to_string()),
            Suffix::Call(_) => {}
            _ => path.push(index_name(suffix).unwrap_or_else(|| "?".into())),
        }
        if matches!(suffix, Suffix::Call(_)) && suffixes.peek().is_some() {
            path = vec!["?".into()];
        }
    }
    path.join(".")
}

pub fn simple(call: &FunctionCall) -> Option<(String, Vec<&Expression>)> {
    let Prefix::Name(name) = call.prefix() else { return None };
    let mut callee = name.token().to_string();
    let mut suffixes = call.suffixes().peekable();
    while let Some(Suffix::Index(Index::Dot { name, .. })) = suffixes.peek() {
        callee.push('.');
        callee.push_str(&name.token().to_string());
        suffixes.next();
    }
    let Some(Suffix::Call(Call::AnonymousCall(args))) = suffixes.next() else { return None };
    if suffixes.next().is_some() {
        return None;
    }
    let args = match &**args {
        FunctionArgs::Parentheses { arguments, .. } => arguments.iter().collect(),
        _ => Vec::new(),
    };
    Some((callee, args))
}

fn index_name(suffix: &Suffix) -> Option<String> {
    match suffix {
        Suffix::Index(Index::Dot { name, .. }) => Some(name.token().to_string()),
        Suffix::Index(Index::Brackets { expression, .. }) => string(expression),
        _ => None,
    }
}

fn string(e: &Expression) -> Option<String> {
    match e {
        Expression::String(token) => literal(token),
        _ => None,
    }
}

fn is_symbol(e: &Expression, symbol: &str) -> bool {
    matches!(e, Expression::Symbol(t) if t.token().to_string() == symbol)
}

fn comparison(op: &BinOp) -> bool {
    matches!(
        op,
        BinOp::TwoEqual(_) | BinOp::TildeEqual(_) | BinOp::LessThan(_) | BinOp::LessThanEqual(_) | BinOp::GreaterThan(_) | BinOp::GreaterThanEqual(_)
    )
}

fn concat_parts<'a>(e: &'a Expression, out: &mut Vec<&'a Expression>) {
    match e {
        Expression::BinaryOperator { lhs, binop: BinOp::TwoDots(_), rhs } => {
            concat_parts(lhs, out);
            concat_parts(rhs, out);
        }
        Expression::Parentheses { expression, .. } if matches!(**expression, Expression::BinaryOperator { binop: BinOp::TwoDots(_), .. }) => {
            concat_parts(expression, out)
        }
        _ => out.push(e),
    }
}

fn obfuscated(e: &Expression) -> bool {
    match e {
        Expression::String(token) => matches!(token.token().token_type(), TokenType::StringLiteral { literal, .. } if escapes(literal) >= OBFUSCATED),
        Expression::BinaryOperator { lhs, binop: BinOp::TwoDots(_), rhs } => obfuscated(lhs) || obfuscated(rhs),
        Expression::Parentheses { expression, .. } => obfuscated(expression),
        _ => false,
    }
}

fn escapes(raw: &str) -> usize {
    let b = raw.as_bytes();
    let (mut count, mut i) = (0, 0);
    while i + 1 < b.len() {
        if b[i] == b'\\' && (b[i + 1] == b'x' || b[i + 1].is_ascii_digit()) {
            count += 1;
        }
        i += if b[i] == b'\\' { 2 } else { 1 };
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(src: &str) -> File {
        File::read(&crate::parse_lua(src).unwrap(), true, false)
    }

    #[test]
    fn glued_strings_and_loaded_files() {
        let file = read(
            "local name = GetPlayerName(source)
             local q = 'SELECT * FROM users WHERE name = \"' .. name .. '\"'
             MySQL.query(q)
             MySQL.query(('SELECT %s'):format(x))
             MySQL.query('SELECT ?', { x })
             MySQL.query('SELECT a FROM b WHERE c = ' .. x)
             MySQL.query(('SELECT a FROM %s WHERE c LIKE %s'):format(x, y))
             MySQL.query('SELECT a FROM b WHERE c IN (' .. marks .. ')', x)
             local chunk = LoadResourceFile('a', 'b.lua')
             load(chunk)",
        );
        let query: Vec<_> = file.sites.iter().filter(|s| s.callee == "MySQL.query").map(|s| s.args[0].glued).collect();
        assert_eq!(query, [Some(true), None, None, Some(false), Some(false), None]);
        assert!(file.sites.iter().find(|s| s.callee == "load").unwrap().args[0].file);
    }

    #[test]
    fn loops_with_their_waits_and_calls() {
        let file = read(
            "CreateThread(function()
                while true do
                    local sleep = 1000
                    for _, p in pairs(GetPoints()) do
                        if Near(p) then DrawMarker(p) end
                        Wait(0)
                    end
                    SetTimeout(0, function() Later() end)
                    Citizen.Wait(sleep)
                end
             end)
             repeat Wait(5) until false
             while not Loaded() do Wait(0) end
             while true do for i = 1, 2 do break end end
             while true do for i = 1, 2 do if Done() then return end end end",
        );
        let calls = |l: &Loop| l.calls.iter().map(|&(i, under_if)| (file.sites[i].callee.as_str(), under_if)).collect::<Vec<_>>();
        let summary: Vec<_> = file.loops.iter().map(|l| (l.forever, l.exits, l.each, l.waits.clone())).collect();
        assert_eq!(
            summary,
            [
                (true, false, false, vec![None]),
                (false, false, true, vec![Some(0.0)]),
                (true, false, false, vec![Some(5.0)]),
                (false, false, false, vec![Some(0.0)]),
                (true, false, false, vec![]),
                (false, true, true, vec![]),
                (true, true, false, vec![]),
                (false, true, true, vec![]),
            ]
        );
        assert_eq!(file.loops.iter().map(|l| l.fixed).collect::<Vec<_>>(), [false, false, false, false, false, true, false, true]);
        assert_eq!(
            calls(&file.loops[0]),
            [("pairs", false), ("GetPoints", false), ("Near", true), ("DrawMarker", true), ("Wait", false), ("SetTimeout", false), ("Citizen.Wait", false)]
        );
        assert_eq!(calls(&file.loops[1]), [("Near", true), ("DrawMarker", true), ("Wait", false)]);
        assert_eq!(calls(&file.loops[3]), [("Loaded", false), ("Wait", false)]);
    }
}
