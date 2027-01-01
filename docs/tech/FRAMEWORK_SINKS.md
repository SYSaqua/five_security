# Framework sinks and permission checks (SEC-01 / SEC-02)

The data SEC-01/02 match against. How the rules use it: `DECISIONS.md` Q45 (entry points), Q46 (sinks), Q47 (permission
checks).

Read from source on 2026-10-29 (shallow clones of the default branch). Every row cites `path:line` in the repo
and commit below. After a framework update, re-check the rows the rules use against the new commit.

| Key | Repo | Commit | Commit date | Note |
|---|---|---|---|---|
| ESX | `esx-framework/esx_core` | `03c3fc7cf41c91663d24b55b7989bc12e39ebc98` | 2026-10-18 | es_extended `version '1.16.3'`; paths below are under `[core]/es_extended/` |
| QB | `qbcore-fivem/qb-core` | `9b3cddcce93e5e12cbcf6b47b866b687d32ac7bf` | 2026-08-24 | `qbcore-framework/qb-core` now 301-redirects to `qbcore-fivem/qb-core` |
| QBI | `qbcore-fivem/qb-inventory` | `dc3d07fc60139de569df38c5ac178ed4cada4577` | 2026-09-11 | read because QB item sinks live here, not in qb-core |
| QBX | `Qbox-project/qbx_core` | `58b345e2b53be98928c3e4ee44b100613ac9257f` | 2026-10-22 | `provide 'qb-core'` (fxmanifest.lua:72) |
| OXI | `overextended/ox_inventory` | `b7b9e31d95c6a50cdd8deaddf27e8747af593764` | 2026-10-24 | maintained repo, see below |
| OXL | `overextended/ox_lib` | `ceba54303637989eda3efa7c476a93a741efdd85` | 2026-10-29 | maintained repo, see below |
| CFX | `citizenfx/fivem` `ext/native-decls/` | IsPlayerAceAllowed.md `db50a4c92fedca7dbf85de4a3b27ca2b3675b414` (2018-09-29); RegisterCommand.md `9d4153f89a2e7c30196178531592e632f03ac7f0` (2018-12-18) | | source of docs.fivem.net natives |
| CFXJ | `https://runtime.fivem.net/doc/natives_cfx.json` | fetched 2026-10-29 | | data feed of docs.fivem.net/natives |
| FX | `citizenfx/fivem` | `9ca335d9f8e9ba227b1ff16f6c9b9bb13d176072` | 2026-10-29 | ACE check, `sv_lan` |
| EXA | `esx-framework/esx_addons` | `e998f3d` | 2026-10-27 | `esx_ambulancejob` 1.0.2, `esx_death` |
| QBA | `qbcore-fivem/qb-ambulancejob` | `19bb190` | 2026-08-29 | |
| QBBK | `qbcore-fivem/qb-banking` | `b2dee4e` | 2026-08-24 | accounts of a job: `AddMoney(accountName, amount, reason)` `server.lua:95`, `RemoveMoney` `:117`; qb-management has no such export any more |
| QBXM | `Qbox-project/qbx_medical` | `b5649d2` | 2026-09-30 | |
| QBXR | `Qbox-project/txAdminRecipe` | `0a12aa7` | 2026-10-21 | where Qbox grants the ACE `admin` |
| FORK | a private server (local, no git) | ESX fork, `version '1.10.2'` | | renamed ESX fork on a real server |
| ALL | local copies | es_extended `1.13.4`, qb-core `1.3.0`, qbx_core `1.24.0`, ox_inventory `2.48.0` | | copies in use, compared in §f |

**Where ox_* lives now (GitHub API, 2026-10-29):** `CommunityOx/ox_inventory` is `archived: true` (last push
2026-04-02), `CommunityOx/ox_lib` is `archived: true` (last push 2026-02-20); both are forks whose parent is
`overextended/*`. `overextended/ox_inventory` (push 2026-10-24) and `overextended/ox_lib` (push 2026-10-29) are
`archived: false` and maintained.

**docs.fivem.net:** the rendered pages `docs.fivem.net/natives/?_0x…` are a JS app; a fetch without JS returns a
placeholder native, so the page text was not read. The rows below cite the declaration files the docs are
generated from (CFX) and the JSON feed the docs app loads (CFXJ). Both agree.

---

## a. Getting the player object from `source`

| FW | Accessor | Call form | Returns / methods called as | Cite |
|---|---|---|---|---|
| ESX | `ESX.GetPlayerFromId(source)` | `local xPlayer = ESX.GetPlayerFromId(source)` | xPlayer; methods are closures: `xPlayer.addMoney(…)` (dot). Colon call would pass xPlayer as first arg. | ESX `server/modules/player/lookup.lua:90` |
| ESX | `ESX.GetPlayerFromIdentifier(identifier)` | | xPlayer | ESX `server/modules/player/lookup.lua:96` |
| ESX | `ESX.GetExtendedPlayers(key, val, minimal)` | iteration | xPlayer[] | ESX `server/modules/player/lookup.lua:21` |
| ESX | `ESX.Player(src)` (static player, from `@es_extended/imports.lua`) | `ESX.Player(source).addMoney(100)` | proxy; every method goes through `exports.es_extended:RunStaticPlayerMethod(src, method, …)` | ESX `imports.lua:149-170`, `server/classes/player/static.lua:4-16` |
| ESX | `ESX.ExtendedPlayers(key, val)` | | static players | ESX `imports.lua:175` |
| ESX | shared object | `ESX = exports["es_extended"]:getSharedObject()` or `@es_extended/imports.lua`; legacy `TriggerEvent("esx:getSharedObject", cb)` still handled | | ESX `imports.lua:4`, `shared/main.lua:6`, `shared/main.lua:10` |
| ESX fork | renamed core | `local ESX = exports["my_core"]:getSharedObject()`; `ESX.GetPlayerFromId` keeps its name, so the accessor still matches. Detecting the framework by resource name (`es_extended`) misses it | | FORK `server/common.lua:21`, `server/functions.lua:307` |
| QB | `QBCore.Functions.GetPlayer(source)` | `local Player = QBCore.Functions.GetPlayer(source)` | Player object (metatable class). Core methods callable both ways: `Player.Functions.AddMoney(…)` (dot, wrapper table) and `Player:AddMoney(…)` (colon, class method) | QB `server/functions.lua:46`; class `server/player.lua:36-46`; wrapper `server/player.lua:8-34` |
| QB | `QBCore.Functions.GetPlayerByCitizenId(cid)` / `GetPlayerByLicense` / `GetPlayerByPhone` / `GetOfflinePlayerByCitizenId` | | Player | QB `server/functions.lua:57`, `:71`, `:78`, `:64` |
| QB | core object | `local QBCore = exports['qb-core']:GetCoreObject()` | | QB `shared/main.lua:7-18` |
| QB | methods injected by other resources (`AddPlayerMethod`/`AddMethod`) | **dot only**: `Player.Functions.AddItem(item, amount)`; handler gets no self, so `Player:AddItem` breaks | | QB `server/player.lua:284-289`, `:478-480` |
| QBX | `exports.qbx_core:GetPlayer(source)` | `local player = exports.qbx_core:GetPlayer(source)` | player table; `player.Functions.X(…)` (dot; closures over self) | QBX `server/functions.lua:86`, export `:94`; Functions `server/player.lua:768-985` |
| QBX | `exports.qbx_core:GetPlayerByCitizenId`, `GetPlayerByUserId`, `GetPlayerByPhone`, `GetOfflinePlayer` | | | QBX `server/functions.lua:110`, `:126`, `:138`; `server/player.lua:139` |
| QBX | most sinks are **exports taking an identifier** (source number or citizenid string), no player object needed | `exports.qbx_core:AddMoney(source, 'cash', 100, 'reason')` | `resolvePlayer`: a string is a citizenid (online or offline), a number is a source | QBX `server/player.lua:28-30` |
| QBX | QB bridge | `exports['qb-core']:GetCoreObject()` then `QBCore.Functions.GetPlayer(src)` → same player table | | QBX `bridge/qb/server/main.lua:120-124`, `bridge/qb/server/functions.lua:548` |

---

## b. Sinks

Column "Arg" names the parameter that carries the value a client might control (amount, item, count, coords,
target). "Validation in callee" is what the framework itself rejects; it tells SEC-01 what remains exploitable.

### ESX (es_extended)

| Category | Name | Call form | Arg | Validation in callee | Cite |
|---|---|---|---|---|---|
| money | `addMoney(money, reason)` | `xPlayer.addMoney(n)` | arg1 amount (cash account `'money'`) | rounds; delegates to addAccountMoney (rejects non-number, ≤0) | `server/classes/player/accounts.lua:50` |
| money | `removeMoney(money, reason)` | `xPlayer.removeMoney(n)` | arg1 | same | `accounts.lua:56` |
| money | `setMoney(money)` | `xPlayer.setMoney(n)` | arg1 | asserts number | `accounts.lua:37` |
| money | `addAccountMoney(accountName, money, reason)` | `xPlayer.addAccountMoney('bank', n)` | arg1 account, arg2 amount | rejects non-finite, only `money > 0` acts | `accounts.lua:145` |
| money | `removeAccountMoney(accountName, money, reason)` | | arg1, arg2 | `tonumber`, rejects ≤0 | `accounts.lua:206` |
| money | `setAccountMoney(accountName, money, reason)` | | arg1, arg2 | rejects <0 | `accounts.lua:94` |
| items | `addInventoryItem(itemName, count)` | `xPlayer.addInventoryItem('bread', n)` | arg1 item, arg2 count | | `server/classes/player/inventory.lua:132` |
| items | `removeInventoryItem(itemName, count)` | | arg1, arg2 | | `inventory.lua:164` |
| items | `setInventoryItem(itemName, count)` | | arg1, arg2 | | `inventory.lua:197` |
| items | `setMaxWeight(newWeight)` | | arg1 | | `inventory.lua:258` |
| weapons | `addWeapon(weaponName, ammo)` | `xPlayer.addWeapon('WEAPON_PISTOL', 250)` | arg1 weapon, arg2 ammo | | `server/classes/player/weapons.lua:37` |
| weapons | `addWeaponAmmo(weaponName, ammoCount)` | | arg2 | | `weapons.lua:78` |
| weapons | `updateWeaponAmmo(weaponName, ammoCount)` | | arg2 | | `weapons.lua:91` |
| weapons | `addWeaponComponent(weaponName, weaponComponent)` | | arg1, arg2 | | `weapons.lua:58` |
| weapons | `setWeaponTint(weaponName, weaponTintIndex)` | | | | `weapons.lua:111` |
| weapons | `removeWeapon`, `removeWeaponComponent`, `removeWeaponAmmo` | | | | `weapons.lua:138`, `:171`, `:196` |
| job | `setJob(newJob, grade, onDuty)` | `xPlayer.setJob('police', 4)` | arg1 job, arg2 grade | `ESX.DoesJobExist` check only | `server/classes/player/job.lua:38` |
| group | `setGroup(newGroup)` | `xPlayer.setGroup('admin')` | arg1 | none; rewrites `add_principal identifier.<license> group.<g>` | `server/classes/player/base.lua:246` |
| metadata | `setMeta(index, value, subValue)` | | arg1 key, arg2 value | | `server/classes/player/metadata.lua:52` |
| metadata | `clearMeta(index, subValues)` | | | | `metadata.lua:88` |
| metadata | `set(k, v, replicate)` (custom variables) | | arg2 | | `base.lua:264` |
| metadata | `setName(newName)` | | arg1 | | `base.lua:281` |
| coords | `setCoords(coordinates)` | `xPlayer.setCoords(vec)` | arg1 vector3/vector4/table | validity check only | `base.lua:126` |
| kick | `kick(reason)` | `xPlayer.kick('r')` | target = xPlayer | wraps `DropPlayer` | `base.lua:215` |
| client cmd | `executeCommand(command)` | | arg1 | sends `esx:executeCommand` to that client | `base.lua:292` |
| revive/heal | none in esx_core | | | grep `revive|healPlayer|ban` over whole esx_core: 0 hits (lives in esx_ambulancejob/esx_basicneeds, **not read**) | |
| ban | none in esx_core | | | | |
| **ox mode** | with `Config.CustomInventory == "ox"` these xPlayer methods are replaced: `addAccountMoney`/`removeAccountMoney`/`setAccountMoney` (money becomes ox item), `addInventoryItem(name, count, metadata, slot)` → `ox_inventory.AddItem`, `removeInventoryItem`, `setInventoryItem`, `setMaxWeight`; **all weapon methods become no-ops** (`addWeapon = emptyMethod` …) | | | | `server/classes/overrides/oxinventory.lua:6-8` (gate), `:278`, `:374`, `:386`, `:398`, `:432`, `:453-461` |

### QBCore (qb-core + qb-inventory)

All core methods exist as `Player:Name(...)` and `Player.Functions.Name(...)` (list at `server/player.lua:8-14`).

| Category | Name | Call form | Arg | Validation in callee | Cite (QB unless noted) |
|---|---|---|---|---|---|
| money | `AddMoney(moneytype, amount, reason)` | `Player.Functions.AddMoney('cash', n)` / `Player:AddMoney('cash', n)` | arg1 type, arg2 amount | `tonumber`, rejects <0 | `server/player.lua:185` |
| money | `RemoveMoney(moneytype, amount, reason)` | | arg2 | rejects <0, DontAllowMinus, MinusLimit | `server/player.lua:209` |
| money | `SetMoney(moneytype, amount, reason)` | | arg2 | rejects <0 | `server/player.lua:242` |
| job | `SetJob(job, grade)` | | arg1, arg2 | job must exist in `QBCore.Shared.Jobs` | `server/player.lua:66` |
| gang | `SetGang(gang, grade)` | | arg1, arg2 | gang must exist | `server/player.lua:97` |
| job | `SetJobDuty(onDuty)` | | arg1 | | `server/player.lua:137` |
| metadata | `SetMetaData(meta, val)` | `Player.Functions.SetMetaData('hunger', v)` | arg1 key, arg2 value | clamps only hunger/thirst | `server/player.lua:150` |
| metadata | `SetPlayerData(key, val)` | | arg1 key (any PlayerData field), arg2 | string key only | `server/player.lua:144` |
| metadata | `AddRep(rep, amount)` / `RemoveRep(rep, amount)` | | arg2 | | `server/player.lua:164`, `:172` |
| items | `AddItem(identifier, item, amount, slot, info, reason)` | `exports['qb-inventory']:AddItem(src, 'bread', n)` | arg2 item, arg3 amount, arg5 info | item must exist | QBI `server/functions.lua:711`, export `:802` |
| items | `RemoveItem(identifier, item, amount, slot, reason)` | export | arg2, arg3 | | QBI `server/functions.lua:812`, export `:899` |
| items | `SetInventory(identifier, items, reason)`, `SetItemData(source, itemName, key, val, slot)`, `ClearInventory(source, filterItems)`, `ClearStash(identifier)` | export | | | QBI `server/functions.lua:160/197`, `:206/224`, `:439/466`, `:551/559` |
| items | `Player.Functions.AddItem(item, amount, slot, info, reason)`, `RemoveItem(item, amount, slot, reason)`, `ClearInventory`, `SetInventory` | **dot only**, injected by qb-inventory at `QBCore:Server:PlayerLoaded` | arg1 item, arg2 amount | | QBI `server/main.lua:81-109` |
| (not a sink) | `QBCore.Functions.AddItem(itemName, item)` / `exports['qb-core']:AddItem` | registers an item **definition** in `QBCore.Shared.Items`; not a player give | | | `server/exports.lua:111-128` |
| (not a sink) | `QBCore.Functions.AddJob/AddGang/UpdateJob/RemoveItem…` | shared-data registry, not player | | | `server/exports.lua:50-259` |
| weapons | weapons are items in qb-inventory (no separate core sink) | | | | (no weapon method in `server/player.lua`) |
| coords | none server-side in qb-core; teleport = `TriggerClientEvent('QBCore:Command:TeleportToCoords', target, x, y, z, h)` / `'QBCore:Command:TeleportToPlayer'` | | args x,y,z | client handler | `client/events.lua:20`, `:25`; used `server/commands.lua:101`, `:113` |
| permission | `QBCore.Functions.AddPermission(source, permission)` / `RemovePermission` | | arg2 | `add_principal player.<src> qbcore.<perm>` | `server/functions.lua:578`, `:588` |
| kick | `QBCore.Functions.Kick(source, reason, setKickReason, deferrals)` | | arg1 target | | `server/functions.lua:534` |
| ban | `exports['qb-core']:ExploitBan(playerId, origin)` (export only, not on `QBCore.Functions`) | | arg1 | permanent ban + drop | `server/exports.lua:272-288` |
| extension | `QBCore.Functions.SetMethod/SetField`, `AddPlayerMethod/AddPlayerField` | can replace core behaviour | | | `server/exports.lua:2-31`, `server/player.lua:478-485` |
| revive/heal | none in qb-core (`qb-ambulancejob`, **not read**) | | | | |

### Qbox (qbx_core)

Primary API is exports; `player.Functions.*` is kept and mostly marked `---@deprecated`.

| Category | Export (identifier = source or citizenid) | `player.Functions.*` equivalent | Arg | Validation in callee | Cite (`server/player.lua` unless noted) |
|---|---|---|---|---|---|
| money | `AddMoney(identifier, moneyType, amount, reason)` | `AddMoney(moneytype, amount, reason)` (not deprecated) | arg3 / arg2 amount | finite, rounded, rejects <0 | `:1320` export `:1364`; Functions `:849`; validator `:1306` |
| money | `RemoveMoney(identifier, moneyType, amount, reason)` | `RemoveMoney` | | | `:1371` / `:1423`; `:857` |
| money | `SetMoney(identifier, moneyType, amount, reason)` | `SetMoney` | | | `:1430` / `:1477`; `:865` |
| job | `SetJob(identifier, jobName, grade)` | `SetJob(jobName, grade)` deprecated | | | `:147` / `:192`; `:790` |
| job | `SetJobDuty(identifier, onDuty)` | `SetJobDuty` deprecated | | | `:196` / `:211`; `:806` |
| job | `SetPlayerPrimaryJob(citizenid, jobName)`, `AddPlayerToJob(citizenid, jobName, grade)`, `RemovePlayerFromJob(citizenid, jobName)` | | | | `:238/273`, `:281/337`, `:344/380` |
| gang | `SetGang(identifier, gangName, grade)` | `SetGang` deprecated | | | `:388` / `:433`; `:800` |
| gang | `SetPlayerPrimaryGang`, `AddPlayerToGang(citizenid, gangName, grade)`, `RemovePlayerFromGang` | | | | `:440/484`, `:492/547`, `:554/599` |
| metadata | `SetMetadata(identifier, metadata, value)` (lower-case d) | `SetMetaData(meta, val)` deprecated | | clamps hunger/thirst/stress | `:1162` / `:1228`; `:820` |
| metadata | `SetPlayerData(identifier, key, value)`, `SetCharInfo(identifier, charInfo, value)` | `SetPlayerData`, `SetCreditCard`, `AddJobReputation(amount)` deprecated | | | `:1133/1145`, `:1262/1276`; `:813`, `:948`, `:833` |
| items | none in qbx_core; use ox_inventory exports | `AddItem(item, amount, slot, metadata)` → `exports.ox_inventory:AddItem`; `RemoveItem(item, amount, slot)`; `ClearInventory()`; all deprecated | arg1, arg2 | `'cash'` mapped to ox item `'money'` | `:896`, `:906`, `:936`; mapping `:70-72` |
| permission | `AddPermission(source, permission)` / `RemovePermission` (deprecated) | | arg2 | `add_principal player.<src> group.<perm>` + `add_ace` | `server/functions.lua:296/307`, `:312/340` |
| kick | none; uses `DropPlayer` directly. Bridge `QBCore.Functions.Kick` deprecated | | | | `bridge/qb/server/functions.lua:104-105` |
| ban | `exports.qbx_core:ExploitBan(playerId, origin)` | | arg1 | | `server/functions.lua:478` / `:501` |
| character | `DeleteCharacter` export → `ForceDeleteCharacter(citizenid)` | | arg1 | | `:1530` / `:1553` |
| coords | none; same `QBCore:Command:TeleportToCoords` client event | | | | `client/events.lua:58`; `server/commands.lua:60` |
| revive/heal | none (`qbx_medical`, **not read**) | | | | `server/events.lua:197-199` mentions qbx_medical |

### ox_inventory (exports, `exports.ox_inventory:Name(...)`)

`inv` is a player source (number) or inventory id. Weapons and ammo are items (`'WEAPON_PISTOL'`, `'ammo-9'`);
money is the item `'money'` in ESX/Qbox setups.

| Category | Export | Arg | Validation | Cite `modules/inventory/server.lua` unless noted |
|---|---|---|---|---|
| items/weapons/money | `AddItem(inv, item, count, metadata, slot, cb)` | arg2 item, arg3 count, arg4 metadata | count must be number, rounded, ≤0 rejected | `:1148`, export `:1264` |
| items | `RemoveItem(inv, item, count, metadata, slot, ignoreTotal, strict)` | arg2, arg3 | | `:1358` / `:1467` |
| items | `SetItem(inv, item, count, metadata)` | arg2, arg3 | | `:967` / `:991` |
| items | `SetMetadata(inv, slotId, metadata)`, `SetDurability(inv, slotId, durability)` | arg3 | | `:1048/1092`, `:1027/1041` |
| items | `SwapSlots(fromInventory, toInventory, slot1, slot2)` | | | `:940/952` |
| inventory | `SetMaxWeight(inv, maxWeight)`, `SetSlotCount(inv, slots)` | arg2 | | `:1120/1139`, `:1096/1116` |
| inventory | `ClearInventory(inv, keep)`, `ConfiscateInventory(source)`, `ReturnInventory(source)` | | | `:2124/2203`, `:2066/2080`, `:2082/2120` |
| inventory | `CustomDrop`, `CreateDropFromPlayer(playerId)`, `RegisterStash`, `CreateTemporaryStash`, `setPlayerInventory`, `forceOpenInventory`, `RegisterShop` | | | `:1595`, `:1597`, `:2827`, `:2845`; `server.lua:81`, `:359`; `modules/shops/server.lua:117` |
| money (pefcl) | `addCash(source, amount)`, `removeCash(source, amount)` | arg2 | | `modules/pefcl/server.lua:14`, `:20` |

### ox_lib (permission sinks)

| Name | Effect | Cite `resource/acl/server.lua` |
|---|---|---|
| `lib.addAce(principal, ace, allow)` | `ExecuteCommand('add_ace …')`; a number becomes `player.<n>` | `:14` |
| `lib.removeAce(principal, ace, allow)` | `remove_ace` | `:23` |
| `lib.addPrincipal(child, parent)` | `add_principal`; a number becomes `player.<n>` | `:32` |
| `lib.removePrincipal(child, parent)` | `remove_principal` | `:41` |

### CFX server natives used as sinks (from CFXJ, apiset `server` unless noted)

| Native (Lua name) | Params | Hash |
|---|---|---|
| `DropPlayer` | playerSrc, reason | 0xBA0613E1 |
| `SetEntityCoords` | entity, xPos, yPos, zPos, alive, deadFlag, ragdollFlag, clearArea | 0xDF70B41B |
| `GiveWeaponToPed` | ped, weaponHash, ammoCount, isHidden, bForceInHand | 0xC4D88A85 |
| `SetPlayerRoutingBucket` | playerSrc, bucket | 0x6504EB38 |
| `ExecuteCommand` (shared) | commandString (covers `add_ace`/`add_principal` strings) | 0x561C060B |

---

## c. Permission checks and command wrappers

### Checks (call returns a boolean SEC-02 can accept as a guard)

| FW | Check | What it really tests | Cite |
|---|---|---|---|
| CFX | `IsPlayerAceAllowed(playerSrc, object)` → BOOL | ACE of the player for `object`; server-only | CFX `IsPlayerAceAllowed.md`; CFXJ hash 0xDEDAE23D, apiset server, params `playerSrc, object` |
| CFX | `IsPrincipalAceAllowed(principal, object)` → BOOL | ACE of a principal (shared) | CFX `IsPrincipalAceAllowed.md`; CFXJ 0x37CF52CE |
| ESX | `xPlayer.getGroup()` (compare to `'admin'` etc.) / field `xPlayer.group` | ESX group string | `server/classes/player/base.lua:260`; field set `server/classes/player.lua:161` |
| ESX | `xPlayer.isAdmin()` | `Core.IsPlayerAdmin(src)`: true if `IsPlayerAceAllowed(src, "command")`, **or convar `sv_lan == "true"`**, or group in `Config.AdminGroups` (`owner`, `admin`) | `base.lua:122`; `server/modules/player/admin.lua:6-17`; `shared/config/main.lua:52-55` |
| ESX | field `xPlayer.admin` | snapshot of `Core.IsPlayerAdmin` at player creation (goes stale after setGroup) | `server/classes/player.lua:176` |
| ESX | `Config.AdminGroups` | marked `---@deprecated`, "Will be removed in ESX 1.15", still present in 1.16.3 | `shared/config/main.lua:49-55` |
| QB | `QBCore.Functions.HasPermission(source, permission)` (string or table) | `IsPlayerAceAllowed(source, perm)` for each; qb-core grants `add_ace qbcore.<p> <p> allow` for `god`,`admin`,`mod` | `server/functions.lua:610`; `server/commands.lua:8-14`; `config.lua:117` |
| QB | `QBCore.Functions.GetPermission(source)` | table of configured perms the player has | `server/functions.lua:625` |
| QB | `QBCore.Functions.IsOptin(source)` | includes `HasPermission(source,'admin')` | `server/functions.lua:639` |
| QBX | `IsPlayerAceAllowed(src, 'admin')` used directly (core's own pattern; also `'qbadmin.join'`) | | `server/events.lua:214`, `:230`, `:90` |
| QBX | `exports.qbx_core:HasPermission(source, permission)` (deprecated "use IsPlayerAceAllowed"), `GetPermission` | `IsPlayerAceAllowed` loop | `server/functions.lua:347/361`, `:366/380` |
| QBX | `exports.qbx_core:HasGroup(source, filter)`, `HasPrimaryGroup(source, filter)` | **job/gang membership**, not admin; filter string/array/`{name = minGrade}` | `server/functions.lua:516/521`, `:506/511` |
| QBX | `exports.qbx_core:IsOptin(source)` | `IsPlayerAceAllowed(source,'admin')` inside | `server/functions.lua:385` |
| QBX bridge | `QBCore.Functions.HasPermission` → `exports.qbx_core:HasPermission` | | `bridge/qb/server/functions.lua:672` |

### Wrappers that enforce permission themselves

| Wrapper | Permission arg | Effect | Cite |
|---|---|---|---|
| `RegisterCommand(commandName, handler, restricted)` (CFX) | arg3 BOOL | "If this is a server command and you set this to true, then players will need the command.yourCommandName ace permission to execute this command." Not used on client side. | CFX `RegisterCommand.md`; CFXJ 0x5FA79B0F |
| `ESX.RegisterCommand(name, group, cb, allowConsole, suggestion)` | arg2 string or table of ESX groups | always `RegisterCommand(name, …, true)` plus `add_ace group.<g> command.<name> allow` per group. So the gate is whatever group is passed: `'user'` means every player. Core's own commands route groups through `Core.FilterCommandGroups`, which falls back to `{ "admin" }`. | `server/modules/commands/register.lua:9`, `:51-53`, `:59`, `:186`; `server/modules/commands/context.lua:9-17` |
| `QBCore.Commands.Add(name, help, arguments, argsrequired, callback, permission, ...)` | arg6; extra varargs = more levels | `permission` nil or `'user'` → `restricted = false` (anyone). Otherwise `RegisterCommand(…, true)` + `add_ace qbcore.<perm> command.<name> allow` (skipped for `god`/`user`) | `server/commands.lua:18-64`, IgnoreList `:3-6` |
| `QBCore:CallCommand` net event (qb-core) | | checks `HasPermission(src, 'command.' .. name)` before calling the command callback | `server/events.lua:254-269` |
| `QBCore.Commands.Add` in **Qbox bridge** | arg6 | becomes `lib.addCommand(name, { restricted = 'group.' .. permission })` unless nil/`'user'` (note: `group.<perm>`, not `qbcore.<perm>`) | QBX `bridge/qb/server/commands.lua:4-30` |
| `lib.addCommand(commandName, properties, cb)` (ox_lib ≥3) | `properties.restricted`: `true` / principal string / string[] | `RegisterCommand(name, handler, restricted and true)`; for string/table also `lib.addAce(principal, 'command.<name>')`. `restricted = true` adds no ACE: only principals that already hold `command.<name>` (or a broader grant) pass | OXL `imports/addCommand/server.lua:111-173` (`:149`, `:151-163`) |
| `lib.addCommand(group, name, cb, params)` old syntax / `lib.__addCommand` | arg1 group | detected when arg2 is not a hash or extra args are passed; routed to `__addCommand`. `false` group → `builtin.everyone` (open). Else restricted + `add_ace <group> command.<name>` | OXL `imports/addCommand/server.lua:116-122`; `imports/__addCommand/server.lua:51-52`, `:104-113` |
| Restricted values found in these sources | | `'group.admin'` in qbx_core (19×) and ox_inventory admin commands | QBX `server/commands.lua:42…454`; OXI `server.lua:618`, `:651`, `:684`, `:733`… |

### Client-reachable handlers besides `RegisterNetEvent` (SEC-01 entry points)

| Registration | Handler signature | Cite |
|---|---|---|
| `ESX.RegisterServerCallback(name, cb)` | `cb(source, reply, ...)` | ESX `server/modules/callback.lua:26`; esx_lib `imports/callback/server.lua:478`, call `:500` |
| `QBCore.Functions.CreateCallback(name, cb)` | `cb(source, cb, ...)` via net event `QBCore:Server:TriggerCallback` | QB `server/functions.lua:482`; `server/events.lua:142-149` |
| Qbox bridge `QBCore.Functions.CreateCallback` | same | QBX `bridge/qb/server/main.lua:88` |
| `lib.callback.register(name, cb)` | `cb(source, ...)`, registered as a net event | OXL `imports/callback/server.lua:129-137` |
| `ESX.RegisterCommand` / `QBCore.Commands.Add` / `lib.addCommand` callbacks | args come from chat (client) | as above |

---

### How ACEs inherit (FX `code/client/citicore/se/Security.cpp:186-256`)

- A check on `command.kick` also checks `command`: the object is split at each `.` and every parent is tested.
- An allow on any level grants the levels below. A deny on any level wins over every allow ("deny trumps all").
- `builtin.everyone` is part of every principal set, so `add_ace builtin.everyone <object> allow` opens it to all.
- ESX `isAdmin()` / FORK `server/functions.lua:532` test the object `command` itself. Admin is whoever holds
  `add_ace … command allow`; holding single `command.<name>` entries does not make a player admin, and a
  `command.quit deny` does not take it away.

### Where Qbox grants the ACE `admin`

Not in qbx_core. The Qbox txAdmin recipe writes `permissions.cfg` (QBXR `permissions.cfg:13-19`):
`add_ace group.admin admin allow`, `group.mod mod`, `group.support support`, with `group.admin` inheriting `mod` and
`mod` inheriting `support`. txAdmin adds the owner to `group.admin` through `{{addPrincipalsMaster}}` right before
`exec permissions.cfg` (QBXR `server.cfg:86-87`). At runtime only the deprecated `AddPermission` export adds groups
(QBX `server/functions.lua:296-305`).

### `sv_lan` (FX `code/components/citizen-server-impl/src/InitConnectMethod.cpp`)

Documented under [Server Commands](https://docs.fivem.net/docs/server-manual/server-commands/). Bool convar, default `false` (`:403`). When `true`, connecting players skip the Cfx.re
ticket check (`:625`, `:790`). FxDK sets it for local servers (`citizen-server-fxdk/src/ServerInstance.cpp:115`).
ESX and FORK then count every player as admin.

---

## d. Revive and heal

Revive and heal often run on the client: the server sends a client event to the target. The client-controlled value
is then the target id passed to `TriggerClientEvent` / `xTarget.triggerEvent`.

| FW | Sink | Call form | Arg | Cite |
|---|---|---|---|---|
| ESX | revive | `exports.esx_death:Revive(src, reason)` | arg1 target | EXA `esx_death/server/main.lua:407`, export `:492`; used `esx_ambulancejob/server/main.lua:192` |
| ESX | heal | `TriggerClientEvent('esx_ambulancejob:heal', target, type)` | arg2 target | EXA `esx_ambulancejob/server/main.lua:265` |
| ESX | admin commands | `ESX.RegisterCommand('revive', 'admin', …)`, `ESX.RegisterCommand('reviveall', 'admin', …)` | | EXA `esx_death/server/main.lua:732`, `:753` |
| ESX (old) / FORK | revive | `TriggerClientEvent('esx_ambulancejob:revive', target)`, `xTarget.triggerEvent('esx_ambulancejob:revive')` | target | FORK |
| QB | revive | `TriggerClientEvent('hospital:client:Revive', target)` | arg2 target | QBA `server/main.lua:18`, `:207`, `:214`, `:402` |
| QB | heal | `TriggerClientEvent('hospital:client:HealInjuries', target, 'full')`, `TriggerClientEvent('hospital:client:adminHeal', target)` | arg2 target | QBA `server/main.lua:19`, `:164`, `:444` |
| QB | client-reachable | `RegisterNetEvent('hospital:server:RevivePlayer', function(playerId, isOldMan) …)` | arg1 target from client | QBA `server/main.lua:196` |
| QB | admin commands | `QBCore.Commands.Add('revive'/'aheal', …, 'admin')` | | QBA `server/main.lua:397-409`, `:439-451` |
| QBX | revive | `exports.qbx_medical:Revive(player)` (player table or source) | arg1 target | QBXM `server/main.lua:67-74` |
| QBX | heal | `exports.qbx_medical:Heal(src)`, `exports.qbx_medical:HealPartially(src)`, `exports.qbx_medical:ResetHungerAndThirst(player)` | arg1 target | QBXM `server/main.lua:83`, `:91`, `:65` |
| QBX | admin commands | `lib.addCommand('revive'/'kill'/'aheal', { restricted = 'group.admin' })` | | QBXM `server/main.lua:177-211` |

---

## f. Older versions in use (ALL)

- **ESX 1.13.4:** every xPlayer sink method of §b exists with the same name. 1.16.3 adds methods 1.13.4 lacks
  (`beginAccountOperation`, `refreshJob`, `syncInventory` …), none of them in the sink list. Same `Core.IsPlayerAdmin`
  including `sv_lan` (`server/functions.lua:834-845`), same `ESX.RegisterCommand` (restricted, plus
  `add_ace group.<g> command.<name>`, `:61`, `:188-195`), same ox mode gate `Config.CustomInventory ~= "ox"`
  (`server/classes/overrides/oxinventory.lua:3`), `ESX.Player` static (`imports.lua:123`).
- **qb-core 1.3.0, qbx_core 1.24.0, ox_inventory 2.48.0:** the same export names as the commits in the header. qb-core
  still has `QBCore.Functions.AddItem`, which registers an item definition (`server/exports.lua:127`) and no player `AddItem`.
- **Telling frameworks apart:** qbx_core declares `provide 'qb-core'` (`fxmanifest.lua:72`). A renamed ESX fork
  (FORK) has no `provide`; only its export `getSharedObject` (`server/common.lua:21`) marks it as ESX.

---

## Not verified / open

- Removed legacy names (`Player.Functions.AddItem` in qb-core itself, ESX `xPlayer.getPermissions`) are verified
  absent only at the commits above and in the ALL copies, not traced through history.
- Under `sv_lan true` the ticket check is skipped, and this provider adds `license:` only from ticket data
  (FX `InitConnectMethod.cpp:626-689`), so such a player has no `license:` from it. Other providers were not read.
