-- SEC-01 positive fixture: values that take a detour before they reach the sink, and checks without effect.
local offers = {}

-- A named handler, a second file.
local function onPayout(amount)
    if amount <= 0 then return end
    GiveMoney(source, amount)
end
RegisterNetEvent('market:payout', onPayout)

-- The client names the price.
RegisterNetEvent('market:buy', function(item)
    if not Config.Items[item.name] then return end
    if not Charge(source, item.price) then return end
    ESX.GetPlayerFromId(source).addInventoryItem(item.name, 1)
end)

-- Remembered by one event, paid by the next.
RegisterNetEvent('market:offer', function(reward)
    offers[source] = reward
end)
RegisterNetEvent('market:accept', function()
    ESX.GetPlayerFromId(source).addMoney(offers[source])
end)

-- A list from the client.
RegisterNetEvent('market:basket', function(basket)
    for _, item in pairs(basket) do
        ESX.GetPlayerFromId(source).addInventoryItem(item.name, 1)
    end
end)

-- The check only prints.
RegisterNetEvent('market:sell', function(count)
    if count > 10 then
        print('too many')
    end
    ESX.GetPlayerFromId(source).addMoney(count * 5)
end)

-- Handlers picked from a table.
local actions = {
    ping = function() end,
    bonus = function(id, data) ESX.GetPlayerFromId(id).addMoney(data.amount) end,
}
RegisterNetEvent('market:action', function(name, data)
    actions[name](source, data)
end)

-- The client describes the vehicle it owns from now on.
RegisterNetEvent('market:store', function(props)
    local xPlayer = ESX.GetPlayerFromId(source)
    MySQL.insert('INSERT INTO owned_vehicles (owner, plate, vehicle) VALUES (?, ?, ?)', { xPlayer.identifier, 'AB 123', json.encode(props) })
end)

-- Any event of the server, those meant only for the server included.
RegisterNetEvent('market:relay', function(event)
    TriggerEvent(event)
end)

-- Suspicions: only an upper limit, weight is no limit, a price kept for everybody.
RegisterNetEvent('market:refund', function(amount)
    if amount > Config.MaxPrice then return end
    GiveMoney(source, amount)
end)
RegisterNetEvent('market:carry', function(item, count)
    if not exports.ox_inventory:CanCarryItem(source, item, count) then return end
    exports.ox_inventory:AddItem(source, item, count)
end)
RegisterNetEvent('market:price', function(name, price)
    Config.Items.bread.price = price
end)

-- Any player can take the job, so it says nothing about the amount.
RegisterNetEvent('market:taxi', function(payment)
    local Player = QBCore.Functions.GetPlayer(source)
    if Player.PlayerData.job.name ~= 'taxi' then return end
    Player.Functions.AddMoney('cash', payment)
end)

-- Grades, weapons, reputation and player data go other ways than money.
RegisterNetEvent('market:boss', function(citizenid, job)
    exports.qbx_core:AddPlayerToJob(citizenid, job, 4)
end)
RegisterNetEvent('market:gun', function(weapon)
    GiveWeaponToPed(GetPlayerPed(source), weapon, 50, false, true)
end)
RegisterNetEvent('market:skill', function(amount)
    local Player = QBCore.Functions.GetPlayer(source)
    Player.Functions.AddRep('crafting', amount)
    Player.Functions.SetPlayerData('money', amount)
end)

-- Values behind `...`, and what a callback of another resource's event does.
RegisterNetEvent('market:any', function(...)
    local name, amount = ...
    ESX.GetPlayerFromId(source).addMoney(amount)
end)
RegisterNetEvent('market:licensed', function(amount)
    local xPlayer = ESX.GetPlayerFromId(source)
    TriggerEvent('esx_license:checkLicense', source, 'shop', function(ok)
        xPlayer.addMoney(amount)
    end)
end)

-- One variable, two tables.
RegisterNetEvent('market:save', function(amount)
    local values = {}
    if amount then values = { amount } end
    MySQL.update.await('UPDATE users SET money = ? WHERE id = 1', values)
end)

-- The limit is another value of the client, or holds only on one way.
RegisterNetEvent('market:refund', function(item)
    if item.amount > 50 then item.amount = item.max end
    ESX.GetPlayerFromId(source).addMoney(item.amount)
end)
RegisterNetEvent('market:bonus', function(item)
    if item.fixed then item.amount = 5 end
    ESX.GetPlayerFromId(source).addMoney(item.amount)
end)
RegisterNetEvent('market:swap', function(item)
    if item.amount < 1 or item.amount > 50 then return end
    item.amount = item.wish
    ESX.GetPlayerFromId(source).addMoney(item.amount)
end)

-- A known item is not an owned one.
RegisterNetEvent('market:use', function(item)
    if not Config.Items[item] then return end
    ESX.UseItem(source, item)
end)

-- The money of a job.
RegisterNetEvent('market:deposit', function(amount)
    exports['qb-banking']:AddMoney('police', amount)
end)

function Legacy(event, handler)
    RegisterNetEvent('market:' .. event, function(id, ...)
        local src, params = source, { ... }
        pcall(function() handler(src, function() end, table.unpack(params)) end)
    end)
end
Legacy('safe', function(source, cb, note, amount)
    if #note > 50 then return cb(false) end
    exports['qb-banking']:AddMoney('police', amount)
end)
