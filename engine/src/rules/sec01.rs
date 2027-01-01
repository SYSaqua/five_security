use super::Hits;
use super::flow::{ASKED, CHECKED, Entry, FUNDED, FUNDS, GRADE, HIGH, JOB, Kind, LISTED, LOW, MINE, OWNED, PARTLY, PERM, SCALED, SEEN, STATE, Site, TAKEN, What, Who};
use super::sec12::OWNER;
use super::sinks::{Act, Good, deal, lacking, moves, named};
use crate::Severity::{Critical, High, Low, Medium};

const REVIVE: &[&str] =
    &["esx_ambulancejob:revive", "esx_ambulancejob:heal", "hospital:client:Revive", "hospital:client:HealInjuries", "hospital:client:adminHeal"];
const REVIVE_EXPORTS: &[&str] = &["exports.esx_death.Revive", "exports.qbx_medical.Revive", "exports.qbx_medical.Heal", "exports.qbx_medical.HealPartially"];

const META: &[&str] = &["setMeta", "clearMeta", "set", "SetMetaData", "SetPlayerData"];

const VEHICLE: &[&str] = &["vehicle", "mods", "props", "properties", "model", "hash", "type", "data"];
const WORTH: &[&str] = &["price", "stock", "balance", "money", "cash", "bank", "amount", "count", "fine", "vehicle", "props", "vehicleprops", "mods", "stored", "maxweight", "xp", "points", "coins", "tokens", "credits"];
const STATUS: &[&str] = &["is_dead", "isdead", "dead", "status", "jail", "jaildata", "jail_time", "jailtime", "whitelisted", "iswhitelisted", "hunger", "thirst"];
const NEEDS: &[&str] = &["hunger", "thirst", "stress", "armor"];
const DEAD: &[&str] = &["is_dead", "isdead", "dead"];
const PLAYER: &[&str] = &["money", "accounts", "bank", "cash", "job", "job_grade", "group", "permission_group", "inventory", "loadout"];

const COSMETIC: &[&str] = &["setCoords", "SetCoords", "setName", "setFirstName", "setLastName", "setSkin", "updateCoords", "setMeta", "set", "SetMetaData", "SetPlayerData"];

pub fn revives(s: &Site) -> Option<Who> {
    let event = |i: usize| s.args.get(i).and_then(|a| a.str()).is_some_and(|e| REVIVE.contains(&e));
    match &s.player {
        Some(p) => (s.method() == "triggerEvent" && event(0)).then(|| p.clone()),
        None if &*s.name == "TriggerClientEvent" && event(0) => s.args.get(1).map(|a| a.who()),
        None if REVIVE_EXPORTS.contains(&&*s.name) => s.args.first().map(|a| a.who()),
        None => None,
    }
}

pub fn check(e: &Entry, hits: &mut Hits) {
    if e.kind == Kind::Command {
        return;
    }
    let deals: Vec<_> = e.sites.iter().filter_map(|s| Some((s, deal(s)?))).collect();
    let paid = |p: &str| deals.iter().any(|(_, d)| d.act == Act::Pay && d.amount.is_some_and(|a| a.deep().contains_key(p)));
    let moved = |p: &str| deals.iter().any(|(_, d)| d.amount.is_some_and(|a| a.deep().contains_key(p)));
    let gives = deals.iter().any(|(_, d)| d.act == Act::Gain) || e.sites.iter().any(stores_vehicle);

    let paid_job = |s: &&Site| s.facts.sender & (PERM | JOB | GRADE) == PERM | JOB && deal(s).is_some_and(|d| d.act == Act::Gain && d.player == Who::Own && d.good == Good::Money);
    for s in e.sites.iter().filter(|s| s.facts.sender & PERM == 0 || paid_job(s)) {
        // An offer that only the player it names can accept.
        let agreed = |v: &super::flow::V| v.kept && s.facts.sender & MINE != 0;
        let unread = |paths: &super::flow::Paths| paths.iter().any(|(p, b)| s.known(p, *b) & (SEEN | PARTLY) != 0);
        let sure = |paths: &super::flow::Paths| s.facts.sender & ASKED == 0 && !unread(paths);
        if let Some(who) = revives(s) {
            let open: super::flow::Paths = named(&who).into_iter().filter(|(p, b)| s.known(p, *b) & CHECKED == 0).collect();
            if !open.is_empty() {
                hits.add("SEC-01", High, sure(&open), s, "sec01.target");
            }
        }
        if &*s.name == "TriggerEvent" && s.args.first().is_some_and(|a| !a.glued && !lacking(s, a, LISTED).is_empty()) {
            hits.add("SEC-01", High, true, s, "sec01.event");
        }
        if matches!(&*s.name, "CreateVehicle" | "CreateVehicleServerSetter" | "ESX.OneSync.SpawnVehicle" | "QBCore.Functions.SpawnVehicle" | "QBCore.Functions.CreateVehicle")
            && s.args.iter().take(2).any(|a| !lacking(s, a, LISTED | OWNED).is_empty() && !matches!(a.what, What::Pos(_)))
        {
            hits.add("SEC-01", Medium, false, s, "sec01.spawn");
        }
        if &*s.name == "#store"
            && !s.args[1].deep().keys().any(|p| moved(p))
            && s.args[0].str().is_some_and(|k| WORTH.contains(&k.to_ascii_lowercase().as_str()))
            && !(lacking(s, &s.args[1], LISTED | HIGH).is_empty() && lacking(s, &s.args[1], LISTED | LOW).is_empty())
        {
            hits.add("SEC-01", Medium, false, s, "sec01.stored");
        }
        let key = || s.args.first().and_then(|a| a.str()).map(str::to_ascii_lowercase).unwrap_or_default();
        let sent = |bits: u16| s.args.get(1).is_some_and(|a| !lacking(s, a, bits).is_empty());
        if s.player.is_some() && (s.method() == "set" && STATUS.contains(&&*key()) && sent(LISTED) || s.method() == "SetMetaData" && NEEDS.contains(&&*key()) && sent(LISTED | HIGH)) {
            hits.add("SEC-01", Medium, false, s, "sec01.status");
        }
        if s.player.is_some() && deal(s).is_none() && ["set", "Set", "update", "Update"].iter().any(|p| s.method().starts_with(p)) && !COSMETIC.contains(&s.method()) {
            let open: super::flow::Paths = s.args.iter().flat_map(|a| lacking(s, a, LISTED | HIGH)).collect();
            if !open.is_empty() {
                hits.add("SEC-01", Medium, false, s, "sec01.setter");
            }
        }
        if &*s.name == "ExecuteCommand" && s.args.first().is_some_and(|a| !lacking(s, a, LISTED).is_empty()) {
            hits.add("SEC-01", Critical, true, s, "sec01.command");
        }
        if s.player.is_some() && META.contains(&s.method()) || s.method() == "SetMetadata" {
            let key = s.args.get(usize::from(s.player.is_none())).map(|a| lacking(s, a, LISTED)).unwrap_or_default();
            if !key.is_empty() {
                hits.add("SEC-01", High, sure(&key), s, "sec01.value");
            }
        }
        if s.player.is_some() && s.method() == "SetPlayerData" && PLAYER.contains(&&*key()) && sent(LISTED | HIGH) {
            hits.add("SEC-01", High, sure(&lacking(s, &s.args[1], LISTED | HIGH)), s, "sec01.value");
        }
        let alive = |v: &super::flow::V| v.falsy() || matches!(v.what, What::Num(0.0));
        if matches!(e.kind, Kind::Event | Kind::Callback)
            && s.facts.sender & (ASKED | STATE | FUNDS | TAKEN) == 0
            && s.query.as_deref().is_some_and(|q| q.own && q.verb == "UPDATE" && q.columns.iter().any(|c| !c.filter && DEAD.contains(&c.name.as_str()) && alive(&c.value)))
        {
            hits.add("SEC-01", Medium, false, s, "sec01.status");
        }
        if let Some(q) = s.query.as_deref().filter(|q| q.writes()) {
            for c in q.columns.iter().filter(|c| !c.filter) {
                let vehicle = q.table.contains("vehicle") && VEHICLE.contains(&c.name.as_str());
                let player = matches!(q.table.as_str(), "users" | "players" | "characters") && PLAYER.contains(&c.name.as_str());
                let open = lacking(s, &c.value, LISTED | HIGH);
                if (vehicle || player) && !open.is_empty() {
                    hits.add("SEC-01", High, sure(&open), s, if vehicle { "sec01.vehicle" } else { "sec01.value" });
                } else if WORTH.contains(&c.name.as_str()) && !c.value.deep().keys().any(|p| moved(p)) && (!open.is_empty() || !lacking(s, &c.value, LISTED | LOW).is_empty()) {
                    hits.add("SEC-01", Medium, false, s, "sec01.stored");
                } else if STATUS.contains(&c.name.as_str()) && !lacking(s, &c.value, LISTED).is_empty() {
                    hits.add("SEC-01", Medium, false, s, "sec01.status");
                }
            }
        }
        let Some(d) = deal(s) else { continue };
        match d.act {
            Act::Gain => {
                if let Some(a) = d.amount {
                    let limited = |p: &str, bits: u16| bits & (HIGH | LISTED) != 0 || ((bits & FUNDED != 0 || s.facts.sender & TAKEN != 0) && paid(p));
                    let open: super::flow::Paths = a.deep().into_iter().filter(|(p, b)| !limited(p, s.known(p, *b))).collect();
                    if !open.is_empty() {
                        hits.add("SEC-01", if d.good == Good::Money { Critical } else { High }, sure(&open) && !agreed(a), s, "sec01.amount");
                    } else if !lacking(s, a, LOW | LISTED).is_empty() {
                        hits.add("SEC-01", Medium, false, s, "sec01.negative");
                    }
                }
                if let Some(w) = d.what {
                    let traded = |p: &str| deals.iter().any(|(_, d)| d.act == Act::Pay && d.what.is_some_and(|w| w.deep().contains_key(p)));
                    let has = s.method() == "UseItem" && s.facts.sender & FUNDS != 0;
                    let open: super::flow::Paths = if has { Default::default() } else { lacking(s, w, if s.method() == "UseItem" { OWNED } else { LISTED | OWNED }) };
                    let open: super::flow::Paths = open.into_iter().filter(|(p, _)| !traded(p)).collect();
                    if !open.is_empty() {
                        hits.add("SEC-01", High, sure(&open) && !agreed(w), s, "sec01.item");
                    }
                }
            }
            Act::Pay => {
                if let Some(a) = d.amount {
                    let gained = |p: &str| {
                        deals.iter().any(|(_, d)| d.act == Act::Gain && d.amount.is_some_and(|a| a.deep().contains_key(p))) || e.sites.iter().any(|s| moves(s, p))
                    };
                    let limits = |p: &str, b: u16| s.known(p, b) & (LOW | HIGH);
                    let price: super::flow::Paths = lacking(s, a, LISTED).into_iter().filter(|(p, b)| !gained(p) && (limits(p, *b) & LOW == 0 || *b & SCALED == 0)).collect();
                    let free = price.iter().any(|(p, b)| limits(p, *b) != LOW | HIGH);
                    if !price.is_empty() && d.good == Good::Money {
                        hits.add("SEC-01", if gives { Critical } else { Medium }, free && !unread(&price), s, "sec01.price");
                    } else if !lacking(s, a, LOW | LISTED).is_empty() {
                        hits.add("SEC-01", Medium, false, s, "sec01.negative");
                    }
                }
                if let Some(w) = d.what.filter(|w| gives && !lacking(s, w, LISTED).is_empty()) {
                    let traded = deals.iter().any(|(_, d)| d.act == Act::Gain && d.what.is_some_and(|g| w.deep().keys().any(|p| g.deep().contains_key(p))));
                    if !traded {
                        hits.add("SEC-01", Low, d.good == Good::Money, s, "sec01.account");
                    }
                }
            }
            Act::Set => {
                let open = [d.what, d.amount].into_iter().flatten().map(|v| lacking(s, v, LISTED | HIGH)).find(|p| !p.is_empty());
                if let Some(open) = open {
                    hits.add("SEC-01", High, sure(&open), s, "sec01.value");
                }
            }
        }
        if d.act == Act::Gain && !s.turns.is_empty() {
            hits.add("SEC-01", High, true, s, "sec01.amount");
        }
    }
}

pub fn stores_vehicle(s: &Site) -> bool {
    s.query.as_deref().is_some_and(|q| q.verb == "INSERT" && q.table.contains("vehicle") && q.columns.iter().any(|c| OWNER.contains(&&*c.name)))
}
