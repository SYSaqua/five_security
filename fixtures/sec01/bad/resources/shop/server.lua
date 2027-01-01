-- SEC-01 positive fixture: each handler passes a value the client sent to a sink unchecked.
RegisterNetEvent('shop:pay', function(amount)
    local xPlayer = ESX.GetPlayerFromId(source)
    xPlayer.addMoney(amount)
end)

RegisterServerEvent('shop:give')
AddEventHandler('shop:give', function(data)
    local Player = QBCore.Functions.GetPlayer(source)
    local count = tonumber(data.count) * 2
    Player.Functions.AddItem(data.item, count)
end)

lib.callback.register('shop:ox', function(source, item, count)
    exports.ox_inventory:AddItem(source, item, count)
end)

ESX.RegisterServerCallback('shop:revive', function(source, cb, target)
    if target then
        ESX.GetPlayerFromId(target).triggerEvent('esx_ambulancejob:revive')
    end
    cb(true)
end)

RegisterNetEvent('shop:heal', function(id)
    local Patient = exports['qb-core']:GetPlayer(id)
    TriggerClientEvent('hospital:client:HealInjuries', Patient.PlayerData.source, 'full')
end)

RegisterNetEvent('shop:run', function(cmd)
    ExecuteCommand('say ' .. cmd)
end)

RegisterNetEvent('shop:meta', function(key, value)
    ESX.GetPlayerFromId(source).setMeta(key, value)
end)

BRIDGE.RegisterServerCallback('shop:more', function(source, cb, amount)
    BRIDGE.AddMoney(source, 'money', amount)
end)

RegisterNetEvent('shop:armor', function(amount)
    QBCore.Functions.GetPlayer(source).Functions.SetMetaData('armor', amount)
end)

-- Coins of the script's own: a negative price passes the comparison.
local wallets = {}
RegisterNetEvent('shop:skin', function(data)
    if wallets[source].coins < data.price then return end
    wallets[source].coins = wallets[source].coins - data.price
end)

-- The client names the account it pays from, black money included.
RegisterNetEvent('shop:bread', function(account)
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.getAccount(account).money < 50 then return end
    xPlayer.removeAccountMoney(account, 50)
    xPlayer.addInventoryItem('bread', 1)
end)

RegisterNetEvent('shop:backpack', function(weight)
    ESX.GetPlayerFromId(source).setMaxWeight(weight)
end)

RegisterNetEvent('shop:testdrive', function(model)
    CreateVehicle(model, 0.0, 0.0, 70.0, 0.0, true, true)
end)
