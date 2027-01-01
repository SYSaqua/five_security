-- SEC-13 negative fixture: the write itself decides, and the lock comes before the wait.
local busy = {}

RegisterNetEvent('town:redeem', function(code)
    local xPlayer = ESX.GetPlayerFromId(source)
    local row = MySQL.single.await('SELECT reward FROM codes WHERE code = ?', { tostring(code) })
    if not row then return end
    if MySQL.update.await('DELETE FROM codes WHERE code = ?', { tostring(code) }) < 1 then return end
    xPlayer.addMoney(row.reward)
end)

RegisterNetEvent('town:upgrade', function()
    local src = source
    local xPlayer = ESX.GetPlayerFromId(src)
    Wait(500)
    if xPlayer.getMoney() < 1000 then return end
    xPlayer.removeMoney(1000)
    xPlayer.addInventoryItem('upgrade', 1)
end)

RegisterNetEvent('town:late', function()
    local src = source
    Wait(100)
    print(src)
end)

RegisterNetEvent('town:finish', function()
    local src = source
    if not busy[src] then return end
    busy[src] = nil
    Wait(1000)
    ESX.GetPlayerFromId(src).addMoney(100)
end)

AddEventHandler('town:payday', function()
    for _, id in ipairs(GetPlayers()) do
        local xPlayer = ESX.GetPlayerFromId(id)
        if xPlayer then xPlayer.showNotification('payday') end
    end
end)

RegisterNetEvent('town:cash', function(code)
    local src = source
    local row = MySQL.single.await('SELECT reward FROM vouchers WHERE code = ? AND used = 0', { tostring(code) })
    if not row then return end
    if MySQL.update.await('UPDATE vouchers SET used = 1 WHERE code = ? AND used = 0', { tostring(code) }) < 1 then return end
    ESX.GetPlayerFromId(src).addMoney(row.reward)
end)

-- The framework calls this only for someone who has the item.
ESX.RegisterUsableItem('bread', function(source)
    local xPlayer = ESX.GetPlayerFromId(source)
    xPlayer.removeInventoryItem('bread', 1)
    Wait(3000)
    xPlayer.addInventoryItem('crumbs', 1)
end)

-- Looked after the wait.
RegisterNetEvent('town:melt', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    Wait(500)
    if not xPlayer.hasItem('ore') then return end
    xPlayer.removeInventoryItem('ore', 1)
    xPlayer.addInventoryItem('metal', 1)
end)

-- Paid for: a second call pays a second time.
RegisterNetEvent('town:kiosk', function()
    local Player = QBCore.Functions.GetPlayer(source)
    local row = MySQL.single.await('SELECT price FROM kiosks WHERE id = 1')
    if not row or not Player.Functions.RemoveMoney('cash', row.price) then return end
    MySQL.update.await('UPDATE kiosks SET sold = sold + 1 WHERE id = 1')
    Player.Functions.AddItem('bread', 1)
end)
RegisterNetEvent('town:grind', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    Wait(500)
    if xPlayer.getInventoryItem('ore').count == 0 then return end
    xPlayer.removeInventoryItem('ore', 1)
    xPlayer.addInventoryItem('dust', 1)
end)

-- Another resource's handler may answer at once.
RegisterNetEvent('town:ask', function()
    TriggerEvent('society:get', 'police', function(account)
        print(source, account)
    end)
end)

-- The database keeps one row per key.
RegisterNetEvent('town:register', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    local row = MySQL.single.await('SELECT id FROM citizens WHERE identifier = ?', { xPlayer.identifier })
    if row then return end
    MySQL.insert.await('INSERT IGNORE INTO citizens (identifier, name) VALUES (?, ?)', { xPlayer.identifier, xPlayer.getName() })
end)

-- A call in progress blocks the next one.
local joining = {}
RegisterNetEvent('town:join', function()
    local src = source
    if joining[src] then return end
    joining[src] = true
    local xPlayer = ESX.GetPlayerFromId(src)
    local row = MySQL.single.await('SELECT id FROM citizens WHERE identifier = ?', { xPlayer.identifier })
    if not row then
        MySQL.insert.await('INSERT INTO citizens (identifier, name) VALUES (?, ?)', { xPlayer.identifier, xPlayer.getName() })
    end
end)

-- Found, not missing: one more row each time is what it is for.
RegisterNetEvent('town:visit', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    local row = MySQL.single.await('SELECT id FROM visits WHERE identifier = ?', { xPlayer.identifier })
    if not row then return end
    MySQL.insert.await('INSERT INTO visits (identifier) VALUES (?)', { xPlayer.identifier })
end)

-- The entry keeps a second call out, so it has to stay until the end.
local paying = {}
RegisterNetEvent('town:refund', function()
    local src = source
    local xPlayer = ESX.GetPlayerFromId(src)
    if paying[src] then return end
    paying[src] = true
    if not xPlayer.removeMoney(100) then return end
    Wait(500)
    paying[src] = nil
    xPlayer.addMoney(100)
end)

-- Saving the character is not the record the gift depends on.
local function save(id, data) MySQL.update.await('UPDATE characters SET hunger = 100 WHERE id = ?', { id }) end
local function check(id, data) save(id, data) end
local function login(id, data) check(id, data) end
local function begin(id, data) login(id, data) end
RegisterNetEvent('town:begin', function(data)
    local xPlayer = ESX.GetPlayerFromId(source)
    if Player(source).state.playing then return end
    local all = MySQL.query.await('SELECT id FROM characters WHERE owner = ?', { xPlayer.identifier })
    if #all > 3 then return end
    begin(xPlayer.identifier, data)
    xPlayer.addInventoryItem('bread', 1)
end)

RegisterNetEvent('plants:harvest', function(plantId)
    local src = source
    local bags = exports.ox_inventory:GetItemCount(src, 'bag')
    if bags < 5 then return end
    local deleted = MySQL.update.await('DELETE FROM plants WHERE id = ?', { plantId })
    if deleted < 1 then return end
    if not exports.ox_inventory:RemoveItem(src, 'bag', 5) then return end
    exports.ox_inventory:AddItem(src, 'weed', 5)
end)
