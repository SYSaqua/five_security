-- SEC-09 positive fixture: any client can do this as often and from wherever it likes.
RegisterNetEvent('town:reward', function()
    ESX.GetPlayerFromId(source).addMoney(500)
end)

RegisterNetEvent('town:dimension', function(id)
    SetPlayerRoutingBucket(source, id)
end)

RegisterNetEvent('town:heal', function()
    TriggerClientEvent('esx_ambulancejob:revive', source)
end)

RegisterNetEvent('town:shout', function(text)
    TriggerClientEvent('chat:addMessage', -1, { args = { text } })
end)

RegisterNetEvent('town:report', function(text)
    PerformHttpRequest(Config.Url, function() end, 'POST', json.encode({ content = text }))
end)

-- The client says what it used up, or leaves it out.
RegisterNetEvent('town:eaten', function()
    ESX.GetPlayerFromId(source).removeInventoryItem('bread', 1)
end)

-- Set once when the account is made, but open forever.
RegisterNetEvent('town:pin', function(pin)
    MySQL.update('UPDATE users SET pin = ? WHERE identifier = ?', { pin, ESX.GetPlayerFromId(source).identifier })
end)

RegisterNetEvent('town:unpark', function(plate)
    MySQL.update('UPDATE owned_vehicles SET stored = 0 WHERE plate = ? AND owner = ?', { plate, ESX.GetPlayerFromId(source).identifier })
end)

-- The sender is on the list too, and still everybody else gets it.
RegisterNetEvent('town:whisper', function(text)
    local near = {}
    for _, id in ipairs(GetPlayers()) do near[#near + 1] = id end
    near[#near + 1] = source
    for _, id in ipairs(near) do TriggerClientEvent('chat:addMessage', id, { args = { text } }) end
end)

-- A module that several files add to.
Town = Town or {}
function Town.Clean(text) return text:match('^%s*(.-)%s*$') or '' end
RegisterNetEvent('town:call', function(text)
    text = Town.Clean(text)
    TriggerClientEvent('chat:addMessage', -1, { args = { text } })
end)

-- Losing the items is no price for someone with empty pockets.
RegisterNetEvent('town:respawn', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    for _, item in pairs(xPlayer.inventory) do xPlayer.removeInventoryItem(item.name, item.count) end
    TriggerClientEvent('esx_ambulancejob:revive', xPlayer.source)
end)

-- Anyone can take the job; nothing says a tour was driven.
RegisterNetEvent('town:tour', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.job.name ~= 'bus' then return end
    xPlayer.addMoney(150)
end)

RegisterNetEvent('town:cuff', function(target)
    if ESX.GetPlayerFromId(source).job.name ~= 'police' then return end
    TriggerClientEvent('town:cuffed', target)
end)

-- The ticket stays in the inventory.
ESX.RegisterUsableItem('ticket', function(source)
    MySQL.update('UPDATE users SET vip = 1 WHERE identifier = ?', { ESX.GetPlayerFromId(source).identifier })
end)
