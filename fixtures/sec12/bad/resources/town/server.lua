-- SEC-12 positive fixture: a client names something and nothing says it is theirs.
RegisterNetEvent('town:delete', function(netId)
    DeleteEntity(NetworkGetEntityFromNetworkId(netId))
end)

RegisterNetEvent('town:sellCar', function(plate)
    MySQL.update('DELETE FROM owned_vehicles WHERE plate = ?', { plate })
end)

RegisterNetEvent('town:giveCar', function(owner, plate)
    MySQL.insert('INSERT INTO owned_vehicles (owner, plate) VALUES (?, ?)', { owner, plate })
end)

RegisterNetEvent('town:fine', function(target)
    ESX.GetPlayerFromId(target).removeAccountMoney('bank', 500)
end)

RegisterNetEvent('town:send', function(target)
    SetPlayerRoutingBucket(target, 5)
end)

-- The client fills `source` here.
RegisterNetEvent('town:pay', function(source, item)
    ESX.GetPlayerFromId(source).removeInventoryItem('bread', 1)
end)

-- Meant for the server, open to everybody.
RegisterNetEvent('esx:playerDropped', function(playerId)
    MySQL.update('UPDATE jobs SET active = 0 WHERE player = ?', { playerId })
end)

-- Suspicions: another player's account identifier, any target.
ESX.RegisterServerCallback('town:list', function(source, cb)
    local list = {}
    for _, xPlayer in pairs(ESX.GetExtendedPlayers()) do
        table.insert(list, { id = xPlayer.source, account = xPlayer.identifier })
    end
    cb(list)
end)

RegisterNetEvent('town:message', function(target, text)
    TriggerClientEvent('town:show', target, text)
end)

RegisterNetEvent('town:society', function(name)
    TriggerEvent('esx_addonaccount:getSharedAccount', name, function(account)
        account.removeMoney(100)
    end)
end)

-- Close by is not a key.
RegisterNetEvent('town:unlock', function(netId)
    local vehicle = NetworkGetEntityFromNetworkId(netId)
    if #(GetEntityCoords(GetPlayerPed(source)) - GetEntityCoords(vehicle)) > 5.0 then return end
    SetVehicleDoorsLocked(vehicle, 1)
end)

RegisterNetEvent('town:storage', function(house)
    exports['qb-inventory']:OpenInventory(source, 'house_' .. house)
end)

-- Any employee, not only the boss.
RegisterNetEvent('town:withdraw', function(name, amount)
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.job.name ~= name then return end
    TriggerEvent('esx_addonaccount:getSharedAccount', name, function(account)
        account.removeMoney(amount)
    end)
end)

-- Nobody noted the request.
RegisterNetEvent('town:acceptCarry', function(target)
    if #(GetEntityCoords(GetPlayerPed(source)) - GetEntityCoords(GetPlayerPed(target))) > 5.0 then return end
    TriggerClientEvent('town:carried', target, source)
end)

RegisterNetEvent('town:saveStash', function(stash, items)
    MySQL.insert('INSERT INTO stashes (stash, items) VALUES (:stash, :items) ON DUPLICATE KEY UPDATE items = :items', { stash = stash, items = json.encode(items) })
end)
