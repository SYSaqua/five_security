-- SEC-01 negative fixture: the same detours with a check that holds.
local offers = {}

-- Both limits, through a function.
RegisterNetEvent('market:payout', function(amount)
    GiveMoney(source, Clamp(tonumber(amount) or 0, 0, Config.MaxPrice))
end)

-- The price is the server's, the item one of its own.
RegisterNetEvent('market:buy', function(data)
    local item = Config.Items[data.name]
    if not item or data.count < 1 or data.count > item.max then return end
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.getMoney() < item.price * data.count then return end
    xPlayer.removeMoney(item.price * data.count)
    xPlayer.addInventoryItem(data.name, data.count)
end)

-- A list checked entry by entry.
RegisterNetEvent('market:basket', function(basket)
    for _, item in pairs(basket) do
        if not Known(item.name) then return end
    end
    for _, item in pairs(basket) do
        local price = Config.Items[item.name].price
        local xPlayer = ESX.GetPlayerFromId(source)
        if xPlayer.getMoney() >= price then
            xPlayer.removeMoney(price)
            xPlayer.addInventoryItem(item.name, 1)
        end
    end
end)

-- What an admin sets is the server's choice, also in the next event.
RegisterNetEvent('market:offer', function(reward)
    if not IsAdmin(source) then return end
    offers.reward = { money = reward }
end)
RegisterNetEvent('market:accept', function()
    if offers.reward then
        ESX.GetPlayerFromId(source).addMoney(offers.reward.money)
        offers.reward = nil
    end
end)

-- Handing over what the player has.
RegisterNetEvent('market:transfer', function(target, amount)
    local xPlayer, xTarget = ESX.GetPlayerFromId(source), ESX.GetPlayerFromId(target)
    if not xTarget or amount <= 0 or xPlayer.getMoney() < amount then return end
    xPlayer.removeMoney(amount)
    xTarget.addMoney(amount)
end)

-- The upper limit replaces the value.
RegisterNetEvent('market:tip', function(amount)
    amount = tonumber(amount) or 0
    if amount > 50 then amount = 50 end
    if amount < 1 then return end
    ESX.GetPlayerFromId(source).addMoney(amount)
end)

-- Every ingredient is taken first, as often as it is made.
RegisterNetEvent('market:craft', function(name, count)
    local src, recipe = source, Config.Recipes[name]
    count = tonumber(count)
    if not recipe or not count or count <= 0 then return end
    for _, need in ipairs(recipe.needs) do
        if not exports['qb-inventory']:RemoveItem(src, need.item, need.amount * count) then return end
    end
    exports['qb-inventory']:AddItem(src, recipe.item, count)
end)

-- A number of hours between two limits, times a price of the server.
RegisterNetEvent('market:rent', function(hours)
    hours = tonumber(hours)
    if not hours or hours < 1 or hours > 24 then return end
    local xPlayer, price = ESX.GetPlayerFromId(source), hours * Config.Items.bread.price
    if xPlayer.getMoney() < price then return end
    xPlayer.removeMoney(price)
    xPlayer.addInventoryItem('key', 1)
end)

-- The resource's own function checks what it gets.
Inventory = {}
function Inventory.AddItem(id, item, count)
    if not Config.Items[item] or count < 1 or count > Config.Items[item].max then return false end
    return exports.ox_inventory:AddItem(id, item, count)
end
RegisterNetEvent('market:gift', function(item, count)
    Inventory.AddItem(source, item, count)
end)

-- Qbox switches only to a job the player already has.
RegisterNetEvent('market:switch', function(job)
    local Player = exports.qbx_core:GetPlayer(source)
    exports.qbx_core:SetPlayerPrimaryJob(Player.PlayerData.citizenid, job)
end)

-- The server writes its own value or limit back into what the client sent.
RegisterNetEvent('market:refund', function(item)
    if item.amount < 1 then return end
    if item.amount > 50 then item.amount = 50 end
    ESX.GetPlayerFromId(source).addMoney(item.amount)
end)
RegisterNetEvent('market:bonus', function(item)
    item.amount = 5
    ESX.GetPlayerFromId(source).addMoney(item.amount)
end)
RegisterNetEvent('market:share', function(item)
    item.amount = math.max(1, math.min(item.amount, 50))
    ESX.GetPlayerFromId(source).addMoney(item.amount)
end)
RegisterNetEvent('market:copy', function(item)
    local amount = item.amount
    if amount < 1 or amount > 50 then return end
    item.amount = item.wish
    ESX.GetPlayerFromId(source).addMoney(amount)
end)
RegisterNetEvent('market:lookup', function(data)
    data.item = Config.Items.bread
    ESX.GetPlayerFromId(source).addMoney(data.item.price)
end)

RegisterNetEvent('market:bank', function(data)
    local xPlayer = ESX.GetPlayerFromId(source)
    local cash, bank = xPlayer.getMoney(), xPlayer.getAccount('bank').money
    local amount
    if data.deposit then
        amount = tonumber(data.deposit)
    elseif data.withdraw then
        amount = tonumber(data.withdraw)
    end
    if not amount or amount <= 0 then return end
    amount = ESX.Math.Round(amount)
    if data.deposit and amount <= cash then
        xPlayer.removeMoney(amount)
        xPlayer.addAccountMoney('bank', amount)
    elseif data.withdraw and amount <= bank then
        xPlayer.removeAccountMoney('bank', amount)
        xPlayer.addMoney(amount)
    end
end)

RegisterNetEvent('market:use', function(item)
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.getInventoryItem(item).count < 1 then return end
    ESX.UseItem(source, item)
end)

RegisterNetEvent('market:deposit', function(amount)
    local Player = QBCore.Functions.GetPlayer(source)
    if amount < 1 or Player.Functions.GetMoney('bank') < amount then return end
    Player.Functions.RemoveMoney('bank', amount)
    exports['qb-banking']:AddMoney(Player.PlayerData.job.name, amount)
end)

function Legacy(event, handler)
    RegisterNetEvent('market:' .. event, function(id, ...)
        local src, params = source, { ... }
        pcall(function() handler(src, function() end, table.unpack(params)) end)
    end)
end
Legacy('safe', function(source, cb, amount)
    local Player = QBCore.Functions.GetPlayer(source)
    if amount < 0 or Player.Functions.GetMoney('bank') < amount then return cb(false) end
    exports['qb-banking']:AddMoney('police', amount)
    Player.Functions.RemoveMoney('bank', amount)
end)
