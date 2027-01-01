-- SEC-01 negative fixture: the same sinks with values the server picks or checks.
RegisterNetEvent('shop:buy', function(item)
    local xPlayer = ESX.GetPlayerFromId(source)
    local price = Config.Items[item]
    if not price then return end
    xPlayer.removeMoney(price)
    xPlayer.addInventoryItem(item, 1)
end)

RegisterNetEvent('shop:sell', function(count)
    local Player = QBCore.Functions.GetPlayer(source)
    if count < 1 or count > 10 then return end
    Player.Functions.AddMoney('cash', count * 5)
end)

RegisterNetEvent('shop:admin', function(target, amount)
    if not IsPlayerAceAllowed(source, 'shop.admin') then return end
    ESX.GetPlayerFromId(target).addMoney(amount)
end)

RegisterNetEvent('shop:armor', function(amount)
    QBCore.Functions.GetPlayer(source).Functions.SetMetaData('armor', math.min(amount, 100))
end)

-- A fixed key: the client reports its own status, as qb-ambulancejob does.
RegisterNetEvent('shop:dead', function(isDead)
    QBCore.Functions.GetPlayer(source).Functions.SetMetaData('isdead', isDead)
end)

-- Never registered as a net event: only the server can trigger it.
AddEventHandler('shop:local', function(amount)
    ESX.GetPlayerFromId(source).addMoney(amount)
end)

RegisterNetEvent('shop:reward', function()
    ESX.GetPlayerFromId(source).addMoney(100)
end)

local wallets, prices = {}, { hat = 5 }
RegisterNetEvent('shop:skin', function(name)
    local price = prices[name]
    if not price or wallets[source].coins < price then return end
    wallets[source].coins = wallets[source].coins - price
end)

local accounts = { money = true, bank = true }
RegisterNetEvent('shop:bread', function(account)
    if not accounts[account] then return end
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.getAccount(account).money < 50 then return end
    xPlayer.removeAccountMoney(account, 50)
    xPlayer.addInventoryItem('bread', 1)
end)

RegisterNetEvent('shop:backpack', function(weight)
    weight = tonumber(weight)
    if not weight or weight < 0 or weight > 30 then return end
    ESX.GetPlayerFromId(source).setMaxWeight(weight)
end)

local models = { blista = true }
RegisterNetEvent('shop:testdrive', function(model)
    if not models[model] then return end
    CreateVehicle(model, 0.0, 0.0, 70.0, 0.0, true, true)
end)

-- Dropped by someone who had it: the record names an item that exists.
local dropped = {}
RegisterNetEvent('shop:drop', function(name, count)
    local xPlayer = ESX.GetPlayerFromId(source)
    count = tonumber(count) or 0
    if count < 1 or count > xPlayer.getInventoryItem(name).count then return end
    xPlayer.removeInventoryItem(name, count)
    dropped[#dropped + 1] = { name = name, count = count, free = true }
end)

RegisterNetEvent('shop:pickup', function(id)
    local drop = dropped[id]
    if not drop or not drop.free then return end
    drop.free = false
    ESX.GetPlayerFromId(source).addInventoryItem(drop.name, drop.count)
end)

-- All of it or nothing.
RegisterNetEvent('shop:pickupAll', function(id, count)
    local drop = dropped[id]
    if not drop or count ~= drop.count then return end
    dropped[id] = nil
    ESX.GetPlayerFromId(source).addInventoryItem(drop.name, count)
end)

-- The function that takes the items looks at the count itself.
local Inventory = { held = {} }
function Inventory.RemoveItem(id, name, count)
    count = math.floor(count + 0.5)
    if count > 0 and (Inventory.held[name] or 0) >= count then
        Inventory.held[name] = Inventory.held[name] - count
        return true
    end
    return false
end
RegisterNetEvent('shop:drop', function(name, count)
    Inventory.RemoveItem(source, name, count)
end)
