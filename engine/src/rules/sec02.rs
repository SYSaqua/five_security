use super::ast::File;
use super::{At, Hits};
use super::flow::{ASKED, Entry, JOB, Kind, LISTED, NEAR, PERM, SEEN, Site, V, What, Who, ends};
use super::sinks::{Act, Good, deal, named};
use super::sec01;
use super::sec04::GAP;
use super::sec09::NEARBY;
use crate::Finding;
use crate::Severity::{High, Medium};

pub fn check(e: &Entry, hits: &mut Hits) {
    let gives = e.sites.iter().any(|s| deal(s).is_some_and(|d| d.act == Act::Gain));
    let near = |i: usize| e.sites[i..].iter().any(|s| s.facts.sender & NEAR != 0);
    for (_, s) in e.sites.iter().enumerate().filter(|(i, s)| &*s.name == "#position" && !near(*i)) {
        hits.add("SEC-02", if gives { High } else { Medium }, s.args.iter().all(|a| !a.kept), s, "sec02.client_position");
    }
    let open = |s: &&Site| s.facts.sender & PERM == 0;
    for s in e.sites.iter().filter(open).filter(|s| &*s.name == "#bag" && s.player == Some(Who::Other)) {
        if s.args.iter().take(2).any(|a| !a.deep().is_empty()) {
            hits.add("SEC-02", Medium, false, s, "sec02.global_state");
        }
    }
    for s in e.sites.iter().filter(|s| matches!(e.kind, Kind::Event | Kind::Callback) && s.facts.sender & (PERM | JOB) == PERM | JOB) {
        let free = |v: &V, bits: u16| v.deep().iter().any(|(p, b)| s.known(p, *b) & bits == 0);
        let job = deal(s).filter(|d| d.good == Good::Job).and_then(|d| d.what);
        let column = s.query.as_deref().filter(|q| q.verb == "UPDATE" && matches!(q.table.as_str(), "users" | "players"));
        if let Some(v) = job.or(column.and_then(|q| q.columns.iter().find(|c| !c.filter && c.name == "job")).map(|c| &c.value)).filter(|v| free(v, LISTED)) {
            hits.add("SEC-02", High, s.facts.sender & ASKED == 0 && free(v, LISTED | SEEN), s, "sec02.any_job");
        }
    }
    let hit = match e.kind {
        Kind::Event | Kind::Callback => e.sites.iter().filter(open).find(|s| admin(s, e.id)).map(|s| (s, "sec02.event")),
        Kind::Command => {
            let trade = e.sites.iter().any(|s| deal(s).is_some_and(|d| d.act == Act::Pay));
            e.sites.iter().filter(open).find(|s| admin(s, e.id) || (!trade && chosen(s))).map(|s| (s, "sec02.command"))
        }
        Kind::Item | Kind::Http | Kind::Admin | Kind::Nui => None,
    };
    if let Some((s, key)) = hit {
        hits.add("SEC-02", High, s.facts.sender & ASKED == 0, s, key);
    }
}

pub fn code(file: &File, at: &At, out: &mut Vec<Finding>) {
    out.extend(file.never.iter().map(|byte| at.finding("SEC-02", High, *byte, "sec02.never")));
}

const CLIENT: &[&str] = &[
    "SetVehicleNumberPlateText", "GiveWeaponToPed", "SetPedAmmo", "SetEntityInvincible", "SetPlayerInvincible", "SetEntityVisible", "NetworkOverrideClockTime",
    "SetWeatherTypeNow", "SetWeatherTypeNowPersist", "SetWeatherTypePersist", "SetOverrideWeather", "CreateVehicle", "ESX.Game.SpawnVehicle",
    "QBCore.Functions.SpawnVehicle", "NetworkResurrectLocalPlayer", "SetPedArmour", "AddArmourToPed", "SetVehicleFixed",
];

pub fn client(e: &Entry, hits: &mut Hits) {
    let does = |s: &&Site| {
        let skin = &*s.name == "TriggerEvent" && s.args.first().and_then(|a| a.str()).is_some_and(|e| e.starts_with("skinchanger:"));
        let status = &*s.name == "TriggerEvent" && s.args.first().and_then(|a| a.str()).is_some_and(|e| matches!(e, "esx_status:set" | "esx_status:add"));
        let heals = &*s.name == "SetEntityHealth" && !s.args.get(1).is_some_and(|a| matches!(a.what, What::Num(0.0)));
        CLIENT.contains(&&*s.name) || status || heals || (skin && s.args.iter().any(|a| !a.deep().is_empty())) || (&*s.name == "#bag" && s.args.get(2).is_some_and(|a| !a.falsy()))
    };
    let rights = |n: &str| ["admin", "perm", "allow", "access", "can"].iter().any(|k| n.to_ascii_lowercase().contains(k));
    let asked = |s: &&Site| s.name.to_ascii_lowercase().contains("callback") && s.args.first().and_then(|a| a.str()).is_some_and(rights);
    if e.kind == Kind::Command && let Some(s) = e.sites.iter().take_while(|s| !asked(s)).find(does) {
        hits.add("SEC-02", Medium, false, s, "sec02.client_command");
    }
}

pub fn admin(s: &Site, entry: usize) -> bool {
    let other = || s.args.first().is_some_and(|a| matches!(a.who(), Who::Target(_)) && (a.keys.is_empty() || !a.client.is_empty())) && s.calls.len() <= NEARBY;
    match &s.player {
        Some(p) => s.method() == "setGroup" || (s.method() == "kick" && matches!(p, Who::Target(_))),
        None => match &*s.name {
            // A framework that gives each player the group the server knows.
            "ExecuteCommand" if s.args.first().is_some_and(|a| a.deep().is_empty() && a.text().starts_with("add_principal") && a.text().ends_with(GAP)) => false,
            "ExecuteCommand" | "exports.qbx_core.AddPermission" | "exports.qbx_core.RemovePermission" | "StopResource" | "StartResource" => true,
            "lib.addAce" | "lib.addPrincipal" => led(s, entry) || (s.args.get(1).is_some_and(|a| a.str().is_some()) && s.args[0].str().is_none() && s.args[0].text().starts_with("player.")),
            "lib.removeAce" | "lib.removePrincipal" | "SetConvar" | "SetConvarReplicated" => led(s, entry),
            "DropPlayer" | "exports.qb-core.ExploitBan" | "exports.qbx_core.ExploitBan" => other(),
            c => ends(c, "Functions.AddPermission") || ends(c, "Functions.RemovePermission") || (ends(c, "Functions.Kick") && other()),
        },
    }
}

/// Values of other events are not what this sender chose.
fn led(s: &Site, entry: usize) -> bool {
    let own = format!("{entry}#");
    s.args.iter().any(|a| a.keys.keys().chain(a.deep().keys()).any(|p| p.starts_with(&own)))
}

fn chosen(s: &Site) -> bool {
    let client = |v: &V| !v.deep().is_empty();
    deal(s).is_some_and(|d| d.act != Act::Pay && (d.amount.is_some_and(client) || d.what.is_some_and(client)))
        || sec01::revives(s).is_some_and(|w| named(&w).iter().any(|(p, b)| s.known(p, *b) & SEEN == 0))
        || s.query.as_deref().is_some_and(|q| q.writes() && !q.own && q.columns.iter().any(|c| c.filter && client(&c.value)))
        || (matches!(s.player, Some(Who::Target(_))) && ["set", "add", "remove", "Set", "Add", "Remove"].iter().any(|p| s.method().starts_with(p)))
}
