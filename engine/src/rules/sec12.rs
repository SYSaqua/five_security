use super::Hits;
use super::flow::{ASKED, CHECKED, Entry, FUNDS, GRADE, JOB, Kind, LISTED, NEAR, OWNED, PERM, RECORD, SEEN, STATE, Site, V, What, Who};
use super::sinks::{Act, deal, named};
use super::sql::Query;
use crate::Severity::{High, Low, Medium};

/// Events only the server triggers, for its other resources (esx_core/es_extended `server/`, qb-core `server/events.lua`
/// and `server/player.lua`, FXServer; commits in corpus/sources.txt).
const INTERNAL: &[&str] = &[
    "playerDropped", "playerConnecting", "playerJoining", "onResourceStart", "onResourceStop", "esx:playerLoaded", "esx:playerDropped",
    "esx:playerLogout", "esx:setJob", "esx:setGroup", "esx:onAddInventoryItem", "esx:onRemoveInventoryItem", "QBCore:Server:PlayerLoaded",
    "QBCore:Server:PlayerDropped", "QBCore:Server:OnPlayerUnload", "QBCore:Server:OnJobUpdate", "QBCore:Server:OnGangUpdate", "QBCore:Server:OnMoneyChange",
];

pub const OWNER: &[&str] = &["owner", "identifier", "citizenid", "license", "steam"];

pub fn check(e: &Entry, hits: &mut Hits) {
    if e.kind == Kind::Item {
        return;
    }
    // `function(source, …)` in a net event: the client fills that parameter, the real sender is the global.
    let forged = (e.kind == Kind::Event)
        .then(|| e.params.first())
        .flatten()
        .is_some_and(|p| match &**p {
            "source" | "src" | "_source" => true,
            "playerId" | "player" | "xPlayer" => !e.sites.iter().any(|s| s.player == Some(Who::Own) || s.args.iter().any(V::is_own)),
            _ => false,
        });
    let internal = e.kind == Kind::Event && INTERNAL.contains(&&*e.name);
    if internal {
        let changes = |s: &Site| deal(s).is_some() || s.query.as_deref().is_some_and(|q| q.writes()) || matches!(&*s.name, "[]" | "#store" | "#bag") || (s.player.is_some() && s.method().starts_with("set"));
        hits.place("SEC-12", if e.sites.iter().any(changes) { Medium } else { Low }, e.sites.iter().any(changes), e, "sec12.internal_event");
    }
    let answer = ["accept", "response"].iter().any(|k| e.name.to_ascii_lowercase().contains(k));
    if answer && matches!(e.kind, Kind::Event | Kind::Callback) {
        let asker = |s: &Site| {
            let to = if &*s.name == "TriggerClientEvent" { s.args.get(1).map(|a| a.who()) } else { deal(s).map(|d| d.player) };
            to.is_some_and(|w| named(&w).iter().any(|(p, b)| s.known(p, *b) & (OWNED | LISTED | SEEN) == 0))
        };
        if let Some(s) = e.sites.iter().find(|s| s.facts.sender & (PERM | STATE | RECORD | ASKED) == 0 && asker(s)) {
            hits.add("SEC-12", Medium, false, s, "sec12.consent");
        }
    }
    let mut reported = internal;
    let mut leaked = false;
    let employee = |s: &&Site| s.facts.sender & (PERM | JOB | GRADE) == PERM | JOB && s.args.iter().any(|a| !a.deep().is_empty());
    for s in e.sites.iter().filter(employee).filter(|s| s.name.starts_with("#shared.") && s.method() == "removeMoney") {
        hits.add("SEC-12", Medium, false, s, "sec12.any_employee");
    }
    for s in e.sites.iter().filter(|s| s.facts.sender & PERM == 0) {
        let sure = s.facts.sender & ASKED == 0;
        if &*s.name == "TriggerClientEvent" && s.args.get(1).is_some_and(|a| unchecked(s, &a.who())) {
            hits.add("SEC-12", Low, false, s, "sec12.relay");
        }
        if !leaked && tells_others(s) {
            leaked = true;
            hits.add("SEC-12", Low, false, s, "sec12.leak");
        }
        if e.kind == Kind::Command {
            continue;
        }
        if s.name.starts_with("#shared.") && matches!(s.method(), "removeMoney" | "set" | "removeItem" | "setMoney") {
            hits.add("SEC-12", High, false, s, "sec12.shared");
        }
        let sender = |v: &V| v.client.keys().chain(named(&v.who()).keys()).any(|p| p.ends_with("#0"));
        if forged && !reported && (s.player.as_ref().is_some_and(|w| named(w).keys().any(|p| p.ends_with("#0"))) || s.args.iter().take(2).any(sender)) {
            reported = true;
            hits.add("SEC-12", Medium, true, s, "sec12.forged_source");
            continue;
        }
        let open = |w: &Who| unchecked(s, w);
        let seen = |w: &Who| named(w).iter().any(|(p, b)| s.known(p, *b) & SEEN != 0);
        if matches!(&*s.name, "DeleteEntity" | "DeleteVehicle" | "ESX.Game.DeleteVehicle" | "SetVehicleDoorsLocked" | "FreezeEntityPosition" | "SetEntityCoords" | "SetEntityRoutingBucket" | "SetVehicleNumberPlateText")
            && let Some(What::Ped(w)) = s.args.first().map(|a| &a.what)
            && open(w)
        {
            hits.add("SEC-12", Medium, sure && !seen(w), s, "sec12.entity");
        }
        let free = s.facts.sender & (ASKED | STATE | RECORD | FUNDS) == 0;
        if &*s.name == "SetVehicleDoorsLocked"
            && free
            && let Some(What::Ped(w)) = s.args.first().map(|a| &a.what)
            && !open(w)
            && named(w).iter().any(|(p, b)| s.known(p, *b) & (OWNED | SEEN) == 0)
        {
            hits.add("SEC-12", Medium, false, s, "sec12.lock");
        }
        if free && s.facts.sender & NEAR == 0 && opens(s) && s.args.iter().any(|a| a.deep().iter().any(|(p, b)| s.known(p, *b) & (OWNED | CHECKED | SEEN) == 0)) {
            hits.add("SEC-12", Medium, false, s, "sec12.store");
        }
        if let Some(d) = deal(s).filter(|d| d.act != Act::Gain && open(&d.player)) {
            hits.add("SEC-12", High, sure && !seen(&d.player), s, "sec12.player");
        }
        if let Some(q) = s.query.as_deref() {
            let client = |v: &V| v.deep().iter().any(|(p, b)| s.known(p, *b) & OWNED == 0);
            let sure = sure && !q.columns.iter().any(|c| c.value.deep().iter().any(|(p, b)| s.known(p, *b) & SEEN != 0));
            let code = q.columns.iter().any(|c| c.filter && ["code", "token", "transaction", "voucher"].iter().any(|k| c.name.contains(k)));
            if matches!(q.verb.as_str(), "UPDATE" | "DELETE") && !q.own && !code && q.columns.iter().any(|c| c.filter && client(&c.value)) {
                hits.add("SEC-12", Medium, sure, s, "sec12.record");
            }
            if q.upsert && !code && !q.columns.iter().any(|c| c.value.is_own()) && q.columns.first().is_some_and(|c| client(&c.value)) && q.columns[1..].iter().any(|c| !c.value.deep().is_empty()) {
                hits.add("SEC-12", Medium, sure, s, "sec12.record");
            }
            let own = q.columns.iter().any(|c| OWNER.contains(&c.name.as_str()) && c.value.is_own());
            if q.verb == "INSERT" && !own && q.columns.iter().any(|c| OWNER.contains(&c.name.as_str()) && !(c.name == "identifier" && c.value.glued) && (open(&Who::Target(c.value.deep())) || matches!(&c.value.what, What::Ident(w) if open(w)))) {
                hits.add("SEC-12", Medium, false, s, "sec12.insert");
            }
        }
        let moved = match &s.player {
            Some(w) if s.method() == "setCoords" => Some(w.clone()),
            None if matches!(&*s.name, "SetPlayerRoutingBucket" | "SetPlayerCoords") => s.args.first().map(|a| a.who()),
            _ => None,
        };
        if let Some(w) = moved.filter(open) {
            hits.add("SEC-12", Medium, sure && !seen(&w), s, "sec12.move");
        }
    }
}

fn opens(s: &Site) -> bool {
    let event = &*s.name == "TriggerEvent";
    let name = if event { s.args.first().and_then(|a| a.str()).unwrap_or_default() } else { s.method() }.to_ascii_lowercase();
    (event || s.name.starts_with("exports.")) && name.contains("open") && ["inventory", "stash", "storage", "trunk"].iter().any(|k| name.contains(k))
}

pub fn unchecked(s: &Site, w: &Who) -> bool {
    named(w).iter().any(|(p, b)| s.known(p, *b) & (CHECKED | OWNED | LISTED) == 0)
}

fn tells_others(s: &Site) -> bool {
    let private = |v: &V| {
        let named = |q: &Query| q.star || q.columns.iter().any(|c| c.filter && !c.value.deep().is_empty());
        let mine = |q: &Query| q.columns.iter().any(|c| c.filter && !c.value.client.is_empty() && c.value.client.iter().all(|(p, b)| s.known(p, *b) & OWNED != 0));
        let theirs = |q: &Query| q.columns.iter().any(|c| c.filter && matches!(&c.value.what, What::Ident(Who::Target(_))));
        matches!(&v.what, What::Ident(Who::Other | Who::Target(_)))
            || v.has(&[])
            || v.has(&["pin", "password"])
            || (!matches!(v.what, What::Ident(_))
                && v.db.as_deref().filter(|q| !mine(q)).is_some_and(|q| theirs(q) || named(q) && !q.own && (matches!(q.table.as_str(), "users" | "players") || q.table.contains("own"))))
            || matches!(&v.what, What::Ext(n) if n.starts_with("#shared"))
    };
    let sent = match &*s.name {
        "#reply" => &s.args[..],
        "TriggerClientEvent" => s.args.get(2..).unwrap_or_default(),
        _ => return false,
    };
    sent.iter().any(|a| a.any(&mut |v| private(v)))
}
