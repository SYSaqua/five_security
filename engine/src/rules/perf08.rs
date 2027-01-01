//! With `use_experimental_fxv2_oal` a native reads each argument as its own type (fivem `7ed0acb0`): what is no number becomes
//! 0.0 for a float and 1 for an int (`LuaScriptNatives.cpp:503-553`), and a vector no longer fills three floats
//! (`codegen_out_native_lua.lua:87`).

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use full_moon::ast::{
    Assignment, Ast, BinOp, Block, Expression, FunctionBody, FunctionCall, GenericFor, Index, LocalAssignment, LocalFunction, NumericFor, Parameter, Suffix, UnOp,
    Var,
};
use full_moon::visitors::{Visit, Visitor};

use super::At;
use super::ast::simple;
use super::ir::start;
use crate::manifest::literal;
use crate::{Finding, Severity};

static NATIVES: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
    let pair = |line: &'static str| {
        let mut texts = line.split('"').skip(1).step_by(2);
        Some((texts.next()?, texts.next()?))
    };
    include_str!("../../../knowledge/natives.json").lines().filter_map(pair).collect()
});

/// Whether the native exists on that side.
pub fn exists(name: &str, server: bool, client: bool) -> bool {
    NATIVES.get(name).and_then(|n| n.split(' ').next()).is_some_and(|side| side == "shared" || (side != "server" || !client) && (side != "client" || !server))
}

/// They keep the old handler (`codegen_out_native_lua.lua:2-47`).
const OLD: &[&str] = &[
    "VarString", "DrawGizmo", "GetPedDrawableVariation", "GetPedPaletteVariation", "GetPedTextureVariation", "SetPedComponentVariation", "IsVehicleWindowIntact",
    "FixVehicleWindow", "RemoveVehicleWindow", "RollDownWindow", "RollUpWindow", "SmashVehicleWindow", "NetworkOverrideClockTime",
];

/// The parameters before the first result pointer, for a native that OAL calls (`isSafeNative`, `codegen_out_native_lua.lua:93-132`).
fn params(name: &str) -> Option<impl Iterator<Item = &'static str>> {
    let pointer = |t: &&str| t.ends_with('*') && *t != "char*";
    let mut types = NATIVES.get(name)?.split(' ').skip(1);
    let result = types.next()?;
    let all: Vec<&str> = types.collect();
    let single = all.iter().filter(|t| pointer(t)).count() == 1 && all.last().is_some_and(pointer);
    let old = single || name.starts_with("N_0x") || OLD.contains(&name) || result == "Any*" || all.iter().any(|t| matches!(*t, "Any*" | "Vector3" | "func" | "object"));
    (!old).then(|| all.into_iter().take_while(move |t| !pointer(t)))
}

pub(super) fn check(ast: &Ast, functions: &HashSet<String>, at: &At, out: &mut Vec<Finding>) {
    let mut calls = Calls { functions, scopes: Vec::new(), found: Vec::new() };
    ast.nodes().visit(&mut calls);
    out.extend(calls.found.into_iter().map(|(byte, key)| at.finding("PERF-08", Severity::Medium, byte, key)));
}

struct Calls<'a> {
    functions: &'a HashSet<String>,
    /// Whether each name holds a vector.
    scopes: Vec<HashMap<String, bool>>,
    found: Vec<(usize, &'static str)>,
}

impl Calls<'_> {
    fn own(&self, name: &str) -> Option<bool> {
        self.scopes.iter().rev().find_map(|s| s.get(name).copied())
    }

    fn native(&self, name: &str) -> bool {
        self.own(name).is_none() && !self.functions.contains(name)
    }

    fn vector(&self, e: &Expression) -> bool {
        match e {
            Expression::Parentheses { expression, .. } | Expression::UnaryOperator { unop: UnOp::Minus(_), expression } => self.vector(expression),
            Expression::BinaryOperator { lhs, binop: BinOp::Plus(_) | BinOp::Minus(_) | BinOp::Star(_) | BinOp::Slash(_), rhs } => self.vector(lhs) || self.vector(rhs),
            Expression::Var(Var::Name(name)) => self.own(&name.token().to_string()) == Some(true),
            Expression::Var(Var::Expression(var)) => {
                matches!(var.suffixes().last(), Some(Suffix::Index(Index::Dot { name, .. })) if matches!(name.token().to_string().as_str(), "xyz" | "xy"))
            }
            Expression::FunctionCall(call) => simple(call).is_some_and(|(name, _)| {
                let made = matches!(name.as_str(), "vector2" | "vector3" | "vector4" | "vec2" | "vec3" | "vec4");
                self.native(&name) && (made || NATIVES.get(name.as_str()).is_some_and(|n| n.split(' ').nth(1) == Some("Vector3")))
            }),
            _ => false,
        }
    }

    fn bind(&mut self, names: impl IntoIterator<Item = (String, bool)>) {
        self.scopes.last_mut().expect("a block is open").extend(names);
    }
}

impl Visitor for Calls<'_> {
    fn visit_block(&mut self, _: &Block) {
        self.scopes.push(HashMap::new());
    }

    fn visit_block_end(&mut self, _: &Block) {
        self.scopes.pop();
    }

    fn visit_function_body(&mut self, node: &FunctionBody) {
        let name = |p: &Parameter| if let Parameter::Name(n) = p { Some((n.token().to_string(), false)) } else { None };
        self.scopes.push(node.parameters().iter().filter_map(name).collect());
    }

    fn visit_function_body_end(&mut self, _: &FunctionBody) {
        self.scopes.pop();
    }

    fn visit_numeric_for(&mut self, node: &NumericFor) {
        self.scopes.push(HashMap::from([(node.index_variable().token().to_string(), false)]));
    }

    fn visit_numeric_for_end(&mut self, _: &NumericFor) {
        self.scopes.pop();
    }

    fn visit_generic_for(&mut self, node: &GenericFor) {
        self.scopes.push(node.names().iter().map(|n| (n.token().to_string(), false)).collect());
    }

    fn visit_generic_for_end(&mut self, _: &GenericFor) {
        self.scopes.pop();
    }

    fn visit_local_function(&mut self, node: &LocalFunction) {
        self.bind([(node.name().token().to_string(), false)]);
    }

    fn visit_local_assignment_end(&mut self, node: &LocalAssignment) {
        let mut values = node.expressions().iter();
        let names = node.names().iter().filter_map(|n| {
            let (name, value) = (n.token().to_string(), values.next());
            let same = matches!(value, Some(Expression::Var(Var::Name(v))) if v.token().to_string() == name);
            (!same).then(|| (name, value.is_some_and(|v| self.vector(v))))
        });
        let names: Vec<_> = names.collect();
        self.bind(names);
    }

    fn visit_assignment_end(&mut self, node: &Assignment) {
        let mut values = node.expressions().iter();
        for var in node.variables() {
            let value = values.next();
            let Var::Name(name) = var else { continue };
            let (name, vector) = (name.token().to_string(), value.is_some_and(|v| self.vector(v)));
            let last = self.scopes.len() - 1;
            match self.scopes.iter().rposition(|s| s.contains_key(&name)) {
                Some(i) if i < last => *self.scopes[i].get_mut(&name).expect("just found") &= vector,
                Some(i) => _ = self.scopes[i].insert(name, vector),
                None => _ = self.scopes[0].insert(name, false),
            }
        }
    }

    fn visit_function_call(&mut self, call: &FunctionCall) {
        let Some((name, args)) = simple(call).filter(|(name, _)| self.native(name)) else { return };
        let Some(types) = params(&name) else { return };
        let wrong = args.iter().zip(types).filter(|(_, t)| !matches!(*t, "BOOL" | "bool" | "char*" | "Hash")).find_map(|(arg, _)| match arg {
            Expression::TableConstructor(_) => Some("perf08.type"),
            Expression::String(text) if literal(text).is_some() => Some("perf08.type"),
            _ => self.vector(arg).then_some("perf08.vector"),
        });
        self.found.extend(wrong.zip(start(call).map(|p| p.bytes())).map(|(key, byte)| (byte, key)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natives_that_keep_the_old_handler() {
        let types = |name: &str| params(name).map(Iterator::collect::<Vec<_>>);
        assert_eq!(types("SetEntityCoords").unwrap()[..4], ["Entity", "float", "float", "float"]);
        assert!(exists("TaskWarpPedIntoVehicle", true, true) && exists("DropPlayer", true, false) && exists("GetDistanceBetweenCoords", false, true));
        assert!(!exists("DropPlayer", true, true) && !exists("GetDistanceBetweenCoords", true, false) && !exists("NoSuchNative", true, false));
        assert!(types("DeleteEntity").is_none() && types("SetPedComponentVariation").is_none() && types("NoSuchNative").is_none());
    }
}
