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

-- Read outside of any event.
CreateThread(function()
    for _, id in ipairs(GetPlayers()) do
        if Player(id).state.vip then print(id) end
    end
end)
