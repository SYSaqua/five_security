RegisterNetEvent('state:check', function()
    if Player(source).state.isAdmin then print('admin') end
    if Player(source).state.localOnly then print('local') end
    Player(source).state.isAdmin = false
end)

-- The player's own state bag says who they are.
local shops = {}
RegisterNetEvent('state:withdraw', function(id)
    if shops[id].owner ~= Player(source).state.identifier then return end
    ESX.GetPlayerFromId(source).addMoney(shops[id].balance)
end)

-- Only the server writes this key.
CreateThread(function()
    for _, id in ipairs(GetPlayers()) do
        Player(id).state:set('onDuty', true, true)
        if Player(id).state.onDuty then print(id) end
    end
end)

-- The server has just written it itself.
RegisterNetEvent('state:login', function()
    local src = source
    local xPlayer = ESX.GetPlayerFromId(src)
    Player(src).state:set('job', xPlayer.job.name, true)
    MySQL.update.await('UPDATE users SET last_job = ? WHERE identifier = ?', { Player(src).state.job, xPlayer.identifier })
end)
