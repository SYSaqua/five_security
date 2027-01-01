use super::flow::{Paths, Site, V, Who};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Gain,
    Pay,
    Set,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Good {
    Money,
    Item,
    Job,
}

pub struct Deal<'a> {
    pub act: Act,
    pub good: Good,
    pub what: Option<&'a V>,
    pub amount: Option<&'a V>,
    pub player: Who,
}

type Row = (&'static str, Act, Good, Option<usize>, Option<usize>);

const PLAYER: &[Row] = &[
    ("addMoney", Act::Gain, Good::Money, None, Some(0)),
    ("removeMoney", Act::Pay, Good::Money, None, Some(0)),
    ("setMoney", Act::Set, Good::Money, None, Some(0)),
    ("addAccountMoney", Act::Gain, Good::Money, Some(0), Some(1)),
    ("removeAccountMoney", Act::Pay, Good::Money, Some(0), Some(1)),
    ("setAccountMoney", Act::Set, Good::Money, Some(0), Some(1)),
    ("addInventoryItem", Act::Gain, Good::Item, Some(0), Some(1)),
    ("removeInventoryItem", Act::Pay, Good::Item, Some(0), Some(1)),
    ("setInventoryItem", Act::Set, Good::Item, Some(0), Some(1)),
    ("addWeapon", Act::Gain, Good::Item, Some(0), Some(1)),
    ("addWeaponAmmo", Act::Gain, Good::Item, Some(0), Some(1)),
    ("addWeaponComponent", Act::Gain, Good::Item, Some(1), None),
    ("removeWeapon", Act::Pay, Good::Item, Some(0), None),
    ("removeWeaponAmmo", Act::Pay, Good::Item, Some(0), Some(1)),
    ("addLicense", Act::Gain, Good::Item, Some(0), None),
    ("setJob", Act::Set, Good::Job, Some(0), Some(1)),
    ("AddRep", Act::Gain, Good::Item, None, Some(1)),
    ("AddJobReputation", Act::Gain, Good::Item, None, Some(0)),
    ("AddMoney", Act::Gain, Good::Money, Some(0), Some(1)),
    ("RemoveMoney", Act::Pay, Good::Money, Some(0), Some(1)),
    ("SetMoney", Act::Set, Good::Money, Some(0), Some(1)),
    ("AddItem", Act::Gain, Good::Item, Some(0), Some(1)),
    ("RemoveItem", Act::Pay, Good::Item, Some(0), Some(1)),
    ("SetInventory", Act::Set, Good::Item, Some(0), None),
    ("SetJob", Act::Set, Good::Job, Some(0), Some(1)),
    ("SetGang", Act::Set, Good::Job, Some(0), Some(1)),
];

const FIRST: &[Row] = &[
    ("AddWeapon", Act::Gain, Good::Item, Some(0), Some(1)),
    ("GiveWeapon", Act::Gain, Good::Item, Some(0), Some(1)),
    ("RemoveWeapon", Act::Pay, Good::Item, Some(0), None),
    ("AddLicense", Act::Gain, Good::Item, Some(0), None),
    ("addLicense", Act::Gain, Good::Item, Some(0), None),
    ("UseItem", Act::Gain, Good::Item, Some(0), None),
    ("addCash", Act::Gain, Good::Money, None, Some(0)),
    ("removeCash", Act::Pay, Good::Money, None, Some(0)),
    ("SetItem", Act::Set, Good::Item, Some(0), Some(1)),
    // Qbox names the player by their citizenid. `SetPlayerPrimaryJob` only switches to a job they already have.
    ("AddPlayerToJob", Act::Set, Good::Job, Some(0), Some(1)),
    ("AddPlayerToGang", Act::Set, Good::Job, Some(0), Some(1)),
    ("GiveWeaponToPed", Act::Gain, Good::Item, Some(0), Some(1)),
];

/// Accounts of a job or gang: `AddMoney(accountName, amount, reason)`, qb-banking `server.lua:95-137`. Older servers have them in qb-management.
const SOCIETY: &[Row] = &[("AddMoney", Act::Gain, Good::Money, None, Some(0)), ("RemoveMoney", Act::Pay, Good::Money, None, Some(0))];

/// What a player object answers about the player.
pub const RIGHTS: &[&str] = &["getGroup", "isAdmin", "hasPermission", "HasPermission"];
pub const HOLDS: &[&str] = &["getMoney", "getAccount", "getAccounts", "getInventoryItem", "GetMoney", "getInventory"];
pub const HAS: &[&str] = &["hasItem", "HasItem", "hasWeapon", "HasWeapon", "GetItemByName", "GetItemsByName", "GetItemBySlot"];

/// Whether ESX (small first letter) or QBCore has a player function of this name.
pub fn framework(name: &str) -> bool {
    PLAYER.iter().any(|r| r.0 == name) || [RIGHTS, HOLDS, HAS].iter().any(|l| l.contains(&name))
}

pub fn deal(s: &Site) -> Option<Deal<'_>> {
    if s.inner {
        return None;
    }
    if &*s.name == "TriggerEvent" && s.args.first().and_then(|a| a.str()) == Some("esx_license:addLicense") {
        return Some(Deal { act: Act::Gain, good: Good::Item, what: s.args.get(2), amount: None, player: s.args.get(1).map_or(Who::Other, |a| a.who()) });
    }
    let method = s.method();
    let find = |rows: &'static [Row]| rows.iter().find(|r| r.0 == method);
    let (row, skip, player) = match &s.player {
        Some(p) => (find(PLAYER)?, 0, p.clone()),
        None if (s.name.contains("qb-banking") || s.name.contains("qb-management")) && s.args.len() >= 2 => (find(SOCIETY)?, 1, s.args[0].who()),
        None if (s.name.contains('.') || &*s.name == "GiveWeaponToPed") && s.args.len() >= 2 => {
            let row = find(PLAYER).filter(|r| r.0.starts_with(|c: char| c.is_ascii_uppercase())).or_else(|| find(FIRST))?;
            (row, 1, s.args[0].who())
        }
        None => return None,
    };
    let arg = |i: Option<usize>| s.args.get(i? + skip);
    // In ox_inventory money is an item.
    let cash = arg(row.3).and_then(|a| a.str()).is_some_and(|n| matches!(n, "money" | "black_money" | "cash"));
    Some(Deal { act: row.1, good: if cash { Good::Money } else { row.2 }, what: arg(row.3), amount: arg(row.4), player })
}

pub fn moves(s: &Site, path: &str) -> bool {
    let holds = |v: &V| v.deep().contains_key(path);
    if let Some(q) = s.query.as_deref().filter(|q| q.writes()) {
        return q.columns.iter().any(|c| !c.filter && holds(&c.value));
    }
    let method = s.method();
    s.player.is_none() && ["add", "Add", "deposit", "Deposit", "give", "Give"].iter().any(|p| method.starts_with(p)) && s.args.iter().any(holds)
}

pub fn lacking(s: &Site, v: &V, any: u16) -> Paths {
    v.deep().into_iter().filter(|(p, bits)| s.known(p, *bits) & any == 0).collect()
}

pub fn named(who: &Who) -> Paths {
    match who {
        Who::Target(p) | Who::Sent(p) => p.clone(),
        _ => Paths::new(),
    }
}
