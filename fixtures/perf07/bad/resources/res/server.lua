local pictures = {}

local function isPolice(id)
    local xPlayer = ESX.GetPlayerFromId(id)
    return xPlayer and xPlayer.job.name == 'police'
end

RegisterNetEvent('police:alarm', function()
    pictures[source] = 'picture.png'
    for _, id in ipairs(ESX.GetPlayers()) do
        if isPolice(id) then TriggerClientEvent('police:show', id) end
    end
end)

AddEventHandler('playerDropped', function()
    local players = GetPlayers()
    for i = 1, #players do
        local xTarget = ESX.GetPlayerFromId(players[i])
        TriggerClientEvent('police:gone', -1, xTarget.name)
        GlobalState.players = players
    end
end)

-- Every new lobby sends all of them to everybody.
local lobbies = {}
RegisterNetEvent('res:lobby', function(name)
    table.insert(lobbies, { name = name })
    TriggerClientEvent('res:lobbies', -1, lobbies)
end)

local channels = {}
RegisterNetEvent('res:channel', function(name)
    channels[name] = true
end)
