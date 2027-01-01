-- SEC-09 negative fixture: the same with a state, a place, a price or a pause.
local last, inside = {}, {}
local office = vector3(1.0, 2.0, 3.0)

RegisterNetEvent('town:sell', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.getInventoryItem('fish').count < 1 then return end
    xPlayer.removeInventoryItem('fish', 1)
    xPlayer.addMoney(20)
end)

RegisterNetEvent('town:daily', function()
    if last[source] and os.time() - last[source] < 86400 then return end
    last[source] = os.time()
    ESX.GetPlayerFromId(source).addMoney(500)
end)

RegisterNetEvent('town:enter', function()
    if #(GetEntityCoords(GetPlayerPed(source)) - office) > 5.0 then return end
    inside[source] = true
    SetPlayerRoutingBucket(source, 7)
end)

RegisterNetEvent('town:leave', function()
    if not inside[source] then return end
    inside[source] = nil
    SetPlayerRoutingBucket(source, 0)
end)

RegisterNetEvent('town:heal', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.getMoney() < 100 then return end
    xPlayer.removeMoney(100)
    TriggerClientEvent('esx_ambulancejob:revive', source)
end)

RegisterNetEvent('town:shout', function(text)
    if last[source] and GetGameTimer() - last[source] < 5000 then return end
    last[source] = GetGameTimer()
    TriggerClientEvent('chat:addMessage', -1, { args = { text } })
end)

RegisterNetEvent('town:pin', function(pin)
    local identifier = ESX.GetPlayerFromId(source).identifier
    if MySQL.scalar.await('SELECT pin FROM users WHERE identifier = ?', { identifier }) then return end
    MySQL.update('UPDATE users SET pin = ? WHERE identifier = ?', { pin, identifier })
end)

RegisterNetEvent('town:unpark', function(plate)
    MySQL.update('UPDATE owned_vehicles SET stored = 0 WHERE plate = ? AND owner = ? AND stored = 1', { plate, ESX.GetPlayerFromId(source).identifier })
end)

RegisterNetEvent('town:cuff', function(target)
    if ESX.GetPlayerFromId(source).job.name ~= 'police' then return end
    if #(GetEntityCoords(GetPlayerPed(source)) - GetEntityCoords(GetPlayerPed(target))) > 3.0 then return end
    TriggerClientEvent('town:cuffed', target)
end)

ESX.RegisterUsableItem('ticket', function(source)
    local xPlayer = ESX.GetPlayerFromId(source)
    xPlayer.removeInventoryItem('ticket', 1)
    MySQL.update('UPDATE users SET vip = 1 WHERE identifier = ?', { xPlayer.identifier })
end)

-- Three calls away from the event: part of other work, not a request the client makes.
local function send(text) PerformHttpRequest(GetConvar('town:log', ''), function() end, 'POST', text) end
local function note(item) if item.picture then send(item.picture) end end
local function store(item) note(item) end
local function swap(id, slot) store({ id = id, slot = slot }) end
RegisterNetEvent('town:swap', function(slot)
    swap(source, slot)
end)
