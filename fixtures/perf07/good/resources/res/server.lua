local pictures = {}
local cooldown = {}

RegisterNetEvent('police:alarm', function()
    pictures[source] = 'picture.png'
    cooldown[source] = os.time()
    for _, xPlayer in pairs(ESX.GetExtendedPlayers('job', 'police')) do
        TriggerClientEvent('police:show', xPlayer.source)
    end
    TriggerClientEvent('police:list', -1, GetPlayers())
end)

AddEventHandler('playerDropped', function()
    pictures[source] = nil
    forget(cooldown, source)
end)

for _, id in ipairs({ 1, 2 }) do
    ESX.GetPlayerFromId(id)
end

local lobbies = {}
RegisterNetEvent('res:lobby', function(name)
    local lobby = { name = name }
    table.insert(lobbies, lobby)
    TriggerClientEvent('res:newLobby', -1, lobby)
end)

-- Whoever asks gets the whole list, and so does one player they show it to.
RegisterNetEvent('res:askLobbies', function(friend)
    TriggerClientEvent('res:lobbies', source, lobbies)
    TriggerClientEvent('res:lobbies', friend, lobbies)
end)

local channels, known = {}, { a = true, b = true }
RegisterNetEvent('res:channel', function(name)
    if not known[name] then return end
    channels[name] = true
end)

-- `Wait` taken out of its table still waits.
RegisterNetEvent('res:slowly', function()
    local Wait in Citizen
    for _, name in pairs(channels) do
        TriggerClientEvent('res:one', -1, name)
        Wait(100)
    end
end)

-- Counts down to nothing.
local busy = {}
RegisterNetEvent('res:busy', function()
    busy[source] = (busy[source] or 0) + 1
    Wait(100)
    local count = busy[source] - 1
    busy[source] = count > 0 and count or nil
end)
