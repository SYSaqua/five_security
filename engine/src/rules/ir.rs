use std::rc::Rc;

use full_moon::ast::{
    Assignment, Ast, BinOp, Block, Call as Suffixed, CompoundOp, Expression, Field, FunctionArgs, FunctionBody, FunctionCall, Index, LastStmt,
    LocalAssignment, Parameter, Prefix, Stmt, Suffix, UnOp, Var,
};
use full_moon::node::Node;
use full_moon::tokenizer::{Position, TokenReference};

use crate::manifest::literal;

pub type Name = Rc<str>;

#[derive(Clone, Debug)]
pub enum E {
    Nil,
    Bool(bool),
    Num(Name, f64),
    Str(Name),
    Rest,
    Name(Name),
    Index(Box<E>, Box<E>),
    Call(Box<Call>),
    Func(Rc<Func>),
    Bin(Op, Box<E>, Box<E>),
    Not(Box<E>),
    Neg(Box<E>),
    Len(Box<E>),
    Table(Vec<(Option<E>, E)>),
}

#[derive(Clone, Debug)]
pub struct Call {
    pub callee: E,
    pub method: Option<Name>,
    pub args: Vec<E>,
    pub byte: usize,
}

#[derive(Debug)]
pub struct Func {
    pub params: Vec<Name>,
    pub body: Vec<S>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Math,
    Concat,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}

#[derive(Debug)]
pub enum S {
    Local(Vec<Name>, Vec<E>, usize),
    LocalFunc(Name, Rc<Func>),
    Assign(Vec<E>, Vec<E>, usize),
    Expr(E),
    If(Vec<(E, Vec<S>)>, Option<Vec<S>>, usize),
    Loop(Option<E>, Vec<S>, Option<E>),
    For(Name, E, E, Vec<S>, usize),
    Each(Vec<Name>, Vec<E>, Vec<S>),
    Do(Vec<S>),
    Return(Vec<E>),
    Break,
    Goto(Name),
    Label(Name),
}

impl E {
    pub fn each<'a>(&'a self, see: &mut dyn FnMut(&'a E)) {
        see(self);
        match self {
            E::Index(a, b) | E::Bin(_, a, b) => {
                a.each(see);
                b.each(see);
            }
            E::Not(a) | E::Neg(a) | E::Len(a) => a.each(see),
            E::Call(c) => {
                c.callee.each(see);
                c.args.iter().for_each(|a| a.each(see));
            }
            E::Table(fields) => fields.iter().for_each(|(k, v)| {
                k.iter().for_each(|k| k.each(see));
                v.each(see);
            }),
            _ => {}
        }
    }
}

impl S {
    pub fn exprs(&self) -> Vec<&E> {
        match self {
            S::Local(_, values, _) | S::Return(values) | S::Each(_, values, _) => values.iter().collect(),
            S::Assign(targets, values, _) => targets.iter().chain(values).collect(),
            S::Expr(e) => vec![e],
            S::If(arms, ..) => arms.iter().map(|(cond, _)| cond).collect(),
            S::Loop(cond, _, until) => cond.iter().chain(until).collect(),
            S::For(_, start, end, ..) => vec![start, end],
            S::LocalFunc(..) | S::Do(_) | S::Break | S::Goto(_) | S::Label(_) => Vec::new(),
        }
    }

    pub fn blocks(&self) -> Vec<&[S]> {
        match self {
            S::If(arms, rest, _) => arms.iter().map(|(_, b)| &b[..]).chain(rest.as_deref()).collect(),
            S::Loop(_, b, _) | S::For(_, _, _, b, _) | S::Each(_, _, b) | S::Do(b) => vec![b],
            _ => Vec::new(),
        }
    }
}

pub fn lower(ast: &Ast) -> Vec<S> {
    block(ast.nodes())
}

fn name(token: &TokenReference) -> Name {
    token.token().to_string().into()
}

/// Where a node starts. full_moon 3.0's own `start_position` works out the end too, twice per level: a dozen brackets in
/// each other take it minutes.
pub fn start(node: &impl Node) -> Option<Position> {
    node.tokens().next().map(|t| t.token().start_position())
}

fn byte(node: &impl Node) -> usize {
    start(node).map_or(0, |p| p.bytes())
}

fn block(b: &Block) -> Vec<S> {
    let mut out = Vec::new();
    for s in b.stmts() {
        if let Stmt::LocalAssignment(a) = s && unpacks(a) {
            let table: Vec<E> = a.expressions().iter().take(1).map(expr).collect();
            let named = table.first().filter(|t| plain(t)).cloned();
            if named.is_none() {
                out.push(S::Local(vec![UNPACKED.into()], table, byte(a)));
            }
            let table = named.unwrap_or(E::Name(UNPACKED.into()));
            let names: Vec<Name> = a.names().iter().map(name).collect();
            let values = names.iter().map(|n| E::Index(Box::new(table.clone()), Box::new(E::Str(n.clone())))).collect();
            out.push(S::Local(names, values, byte(a)));
            continue;
        }
        out.extend(statement(s));
    }
    match b.last_stmt() {
        Some(LastStmt::Return(r)) => out.push(S::Return(r.returns().iter().map(expr).collect())),
        Some(_) => out.push(S::Break),
        None => {}
    }
    out
}

const UNPACKED: &str = "in";

fn plain(e: &E) -> bool {
    matches!(e, E::Name(_)) || matches!(e, E::Index(base, key) if matches!((&**base, &**key), (E::Name(_), E::Str(_))))
}

fn unpacks(a: &LocalAssignment) -> bool {
    a.equal_token().is_some_and(|t| t.token().to_string() == "in")
}

fn statement(s: &Stmt) -> Option<S> {
    Some(match s {
        Stmt::LocalAssignment(a) => {
            S::Local(a.names().iter().map(name).collect(), a.expressions().iter().map(expr).collect(), byte(a))
        }
        Stmt::LocalFunction(f) => S::LocalFunc(name(f.name()), function(f.body(), false)),
        Stmt::FunctionDeclaration(f) => {
            let mut names = f.name().names().iter().map(name);
            let mut target = E::Name(names.next()?);
            for n in names.chain(f.name().method_name().map(name)) {
                target = E::Index(Box::new(target), Box::new(E::Str(n)));
            }
            S::Assign(vec![target], vec![E::Func(function(f.body(), f.name().method_name().is_some()))], byte(&**f))
        }
        Stmt::Assignment(a) => assignment(a),
        Stmt::CompoundAssignment(a) => {
            let op = match a.compound_operator() {
                CompoundOp::PlusEqual(_) => Op::Add,
                CompoundOp::MinusEqual(_) => Op::Sub,
                CompoundOp::StarEqual(_) => Op::Mul,
                CompoundOp::SlashEqual(_) => Op::Div,
                _ => Op::Math,
            };
            let target = variable(a.lhs());
            let mut code = false;
            target.each(&mut |e| code |= matches!(e, E::Func(_)));
            let value = E::Bin(op, Box::new(if code { E::Nil } else { target.clone() }), Box::new(expr(a.rhs())));
            S::Assign(vec![target], vec![value], byte(&**a))
        }
        Stmt::FunctionCall(call) => S::Expr(chain(call.prefix(), call.suffixes(), byte(call))),
        Stmt::If(i) => {
            let rest = i.else_if().into_iter().flatten().map(|e| (expr(e.condition()), block(e.block())));
            S::If([(expr(i.condition()), block(i.block()))].into_iter().chain(rest).collect(), i.else_block().map(block), byte(&**i))
        }
        Stmt::While(w) => S::Loop(Some(expr(w.condition())), block(w.block()), None),
        Stmt::Repeat(r) => S::Loop(None, block(r.block()), Some(expr(r.until()))),
        Stmt::NumericFor(f) => S::For(name(f.index_variable()), expr(f.start()), expr(f.end()), block(f.block()), byte(&**f)),
        Stmt::GenericFor(f) => S::Each(f.names().iter().map(name).collect(), f.expressions().iter().map(expr).collect(), block(f.block())),
        Stmt::Do(d) => S::Do(block(d.block())),
        Stmt::Goto(g) => S::Goto(name(g.label_name())),
        Stmt::Label(l) => S::Label(name(l.name())),
        _ => return None,
    })
}

fn assignment(a: &Assignment) -> S {
    S::Assign(a.variables().iter().map(variable).collect(), a.expressions().iter().map(expr).collect(), byte(a))
}

fn function(body: &FunctionBody, method: bool) -> Rc<Func> {
    let params = body.parameters().iter().map(|p| match p {
        Parameter::Name(n) => name(n),
        _ => "...".into(),
    });
    let own = method.then(|| Name::from("self"));
    Rc::new(Func { params: own.into_iter().chain(params).collect(), body: block(body.block()) })
}

fn variable(v: &Var) -> E {
    match v {
        Var::Name(n) => E::Name(name(n)),
        Var::Expression(e) => chain(e.prefix(), e.suffixes(), byte(&**e)),
        _ => E::Nil,
    }
}

const CHAIN: usize = 100;

fn chain<'a>(prefix: &Prefix, suffixes: impl Iterator<Item = &'a Suffix>, byte: usize) -> E {
    let mut e = match prefix {
        Prefix::Name(n) => E::Name(name(n)),
        Prefix::Expression(e) => expr(e),
        _ => E::Nil,
    };
    for suffix in suffixes.take(CHAIN) {
        e = match suffix {
            Suffix::Index(Index::Dot { name: n, .. }) => E::Index(Box::new(e), Box::new(E::Str(name(n)))),
            Suffix::Index(Index::Brackets { expression, .. }) => E::Index(Box::new(e), Box::new(expr(expression))),
            Suffix::Call(Suffixed::AnonymousCall(args)) => E::Call(Box::new(Call { callee: e, method: None, args: arguments(args), byte })),
            Suffix::Call(Suffixed::MethodCall(m)) => {
                E::Call(Box::new(Call { callee: e, method: Some(name(m.name())), args: arguments(m.args()), byte }))
            }
            _ => E::Nil,
        };
    }
    e
}

fn arguments(args: &FunctionArgs) -> Vec<E> {
    match args {
        FunctionArgs::Parentheses { arguments, .. } => arguments.iter().map(expr).collect(),
        FunctionArgs::String(token) => vec![string(token)],
        FunctionArgs::TableConstructor(t) => vec![table(t.fields().iter())],
        _ => Vec::new(),
    }
}

fn call(c: &FunctionCall) -> E {
    chain(c.prefix(), c.suffixes(), byte(c))
}

fn string(token: &TokenReference) -> E {
    E::Str(literal(token).unwrap_or_else(|| token.token().to_string().trim_matches('`').to_string()).into())
}

fn table<'a>(fields: impl Iterator<Item = &'a Field>) -> E {
    let fields = fields.filter_map(|f| {
        Some(match f {
            Field::ExpressionKey { key, value, .. } => (Some(expr(key)), expr(value)),
            Field::NameKey { key, value, .. } => (Some(E::Str(name(key))), expr(value)),
            Field::SetConstructor { name: n, .. } => (Some(E::Str(name(n))), E::Bool(true)),
            Field::NoKey(value) => (None, expr(value)),
            _ => return None,
        })
    });
    E::Table(fields.collect())
}

fn expr(e: &Expression) -> E {
    match e {
        Expression::BinaryOperator { lhs, binop, rhs } => E::Bin(operator(binop), Box::new(expr(lhs)), Box::new(expr(rhs))),
        Expression::Parentheses { expression, .. } => expr(expression),
        Expression::UnaryOperator { unop, expression } => {
            let inner = Box::new(expr(expression));
            match (unop, &*inner) {
                (UnOp::Minus(_), E::Num(text, n)) => E::Num(format!("-{text}").into(), -n),
                (UnOp::Minus(_), _) => E::Neg(inner),
                (UnOp::Not(_), _) => E::Not(inner),
                (UnOp::Hash(_), _) => E::Len(inner),
                _ => E::Bin(Op::Math, inner, Box::new(E::Nil)),
            }
        }
        Expression::Function(f) => E::Func(function(f.body(), false)),
        Expression::FunctionCall(c) => call(c),
        Expression::TableConstructor(t) => table(t.fields().iter()),
        Expression::Number(n) => {
            let text = n.token().to_string();
            let value = match text.to_ascii_lowercase().strip_prefix("0x") {
                Some(hex) => u64::from_str_radix(hex, 16).map_or(f64::MAX, |n| n as f64),
                None => text.parse().unwrap_or(f64::MAX),
            };
            E::Num(text.into(), value)
        }
        Expression::String(s) => string(s),
        Expression::Symbol(s) => match s.token().to_string().as_str() {
            "true" => E::Bool(true),
            "false" => E::Bool(false),
            "..." => E::Rest,
            _ => E::Nil,
        },
        Expression::Var(v) => variable(v),
        _ => E::Nil,
    }
}

fn operator(op: &BinOp) -> Op {
    match op {
        BinOp::Plus(_) => Op::Add,
        BinOp::Minus(_) => Op::Sub,
        BinOp::Star(_) => Op::Mul,
        BinOp::Slash(_) => Op::Div,
        BinOp::TwoDots(_) => Op::Concat,
        BinOp::TwoEqual(_) => Op::Eq,
        BinOp::TildeEqual(_) => Op::Ne,
        BinOp::LessThan(_) => Op::Lt,
        BinOp::LessThanEqual(_) => Op::Le,
        BinOp::GreaterThan(_) => Op::Gt,
        BinOp::GreaterThanEqual(_) => Op::Ge,
        BinOp::And(_) => Op::And,
        BinOp::Or(_) => Op::Or,
        _ => Op::Math,
    }
}
