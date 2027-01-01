-- SEC-12 negative fixture: the same with an owner, a distance or a permission.
local houses = {}

RegisterNetEvent('town:sellCar', function(plate)
    local xPlayer = ESX.GetPlayerFromId(source)
    MySQL.update('DELETE FROM owned_vehicles WHERE plate = ? AND owner = ?', { plate, xPlayer.identifier })
end)

RegisterNetEvent('town:storeCar', function(plate)
    local xPlayer = ESX.GetPlayerFromId(source)
    local row = MySQL.single.await('SELECT owner FROM owned_vehicles WHERE plate = ?', { plate })
    if not row or row.owner ~= xPlayer.identifier then return end
    MySQL.update('UPDATE owned_vehicles SET stored = 1 WHERE plate = ?', { plate })
end)

-- The owner is compared in a loop, the result kept in a flag.
RegisterNetEvent('town:lock', function(id)
    local xPlayer, mine = ESX.GetPlayerFromId(source), false
    for _, house in pairs(houses) do
        if house.id == id then
            if house.owner == xPlayer.identifier then
                mine = true
                break
            end
        end
    end
    if not mine then return end
    MySQL.update('UPDATE houses SET locked = 1 WHERE id = ?', { id })
end)

RegisterNetEvent('town:search', function(target)
    local xTarget = ESX.GetPlayerFromId(target)
    if #(GetEntityCoords(GetPlayerPed(source)) - GetEntityCoords(GetPlayerPed(target))) > 3.0 then return end
    xTarget.removeInventoryItem('bread', 1)
end)

RegisterNetEvent('town:delete', function(netId)
    if ESX.GetPlayerFromId(source).getGroup() ~= 'admin' then return end
    DeleteEntity(NetworkGetEntityFromNetworkId(netId))
end)

-- Two values from a function of the resource.
local function whoami(id)
    local xPlayer = ESX.GetPlayerFromId(id)
    if not xPlayer then return nil end
    return xPlayer, xPlayer.identifier
end
RegisterNetEvent('town:rename', function(plate, name)
    local _, identifier = whoami(source)
    MySQL.update('UPDATE owned_vehicles SET label = ? WHERE plate = ? AND owner = ?', { name, plate, identifier })
end)

-- Only the server triggers it: the open one is in the branch that does not run with this.
if Config.Multi then
    AddEventHandler('town:joined', function(source)
        MySQL.update('UPDATE jobs SET active = 1 WHERE player = ?', { source })
    end)
else
    RegisterNetEvent('town:joined', function() end)
end

RegisterNetEvent('town:unlock', function(netId)
    local vehicle = NetworkGetEntityFromNetworkId(netId)
    if #(GetEntityCoords(GetPlayerPed(source)) - GetEntityCoords(vehicle)) > 5.0 or not exports.keys:HasKeys(source, vehicle) then return end
    SetVehicleDoorsLocked(vehicle, 1)
end)

RegisterNetEvent('town:storage', function(id)
    local house = houses[id]
    if house.owner ~= ESX.GetPlayerFromId(source).identifier then return end
    exports['qb-inventory']:OpenInventory(source, 'house_' .. id)
end)

RegisterNetEvent('town:withdraw', function(name, amount)
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.job.name ~= name or xPlayer.job.grade_name ~= 'boss' then return end
    TriggerEvent('esx_addonaccount:getSharedAccount', name, function(account)
        account.removeMoney(amount)
    end)
end)

local asked = {}
RegisterNetEvent('town:askCarry', function(target)
    if #(GetEntityCoords(GetPlayerPed(source)) - GetEntityCoords(GetPlayerPed(target))) > 5.0 then return end
    asked[target] = source
end)
RegisterNetEvent('town:acceptCarry', function(target)
    if asked[source] ~= target then return end
    asked[source] = nil
    TriggerClientEvent('town:carried', target, source)
end)

RegisterNetEvent('town:saveOutfit', function(name, outfit)
    local owner = ESX.GetPlayerFromId(source).identifier
    MySQL.insert('REPLACE INTO outfits (name, owner, outfit) VALUES (?, ?, ?)', { name, owner, json.encode(outfit) })
end)

-- `identifier` names a store here, not a player.
RegisterNetEvent('town:openStore', function(id)
    if not IsPlayerAceAllowed(source, 'town.store') then
        local near = #(GetEntityCoords(GetPlayerPed(source)) - stores[id].coords) < 3.0
        if not near then return end
    end
    MySQL.insert.await('INSERT IGNORE INTO stores (identifier, weight) VALUES (?, ?)', { ('store:%s'):format(id), 100 })
end)

-- Pays out an offer only the named buyer can accept.
local offers = {}
RegisterNetEvent('town:offer', function(buyer, price)
    offers[#offers + 1] = { buyer = buyer, price = price, seller = source }
end)
RegisterNetEvent('town:accept', function(id)
    local offer = offers[id]
    local xPlayer = ESX.GetPlayerFromId(source)
    if not offer or xPlayer.identifier ~= offer.buyer then return end
    offers[id] = nil
    MySQL.insert.await('INSERT INTO sales (owner, price) VALUES (?, ?)', { xPlayer.identifier, offer.price })
end)

RegisterNetEvent('contacts:add', function(citizenid, name)
    local Player = QBCore.Functions.GetPlayer(source)
    MySQL.insert('INSERT INTO address_book (citizenid, name, owner) VALUES (?, ?, ?)', { citizenid, name, Player.PlayerData.citizenid })
end)
