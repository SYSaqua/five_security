-- SEC-13 positive fixture: a second call passes the check while the first one waits.
RegisterNetEvent('town:redeem', function(code)
    local xPlayer = ESX.GetPlayerFromId(source)
    local row = MySQL.single.await('SELECT reward FROM codes WHERE code = ?', { tostring(code) })
    if not row then return end
    MySQL.update.await('DELETE FROM codes WHERE code = ?', { tostring(code) })
    xPlayer.addMoney(row.reward)
end)

RegisterNetEvent('town:upgrade', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.getMoney() < 1000 then return end
    Wait(500)
    xPlayer.removeMoney(1000)
    xPlayer.addInventoryItem('upgrade', 1)
end)

RegisterNetEvent('town:late', function()
    Wait(100)
    print(source)
end)

RegisterNetEvent('town:open', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    Wait(3000)
    xPlayer.removeInventoryItem('box', 1)
    xPlayer.addInventoryItem('prize', 1)
end)

-- Suspicions: the lock ends after the wait, two buyers for one house.
local working = {}
RegisterNetEvent('town:start', function()
    if #(GetEntityCoords(GetPlayerPed(source)) - vector3(1.0, 2.0, 3.0)) > 5.0 then return end
    working[source] = true
end)
RegisterNetEvent('town:finish', function()
    local src = source
    if not working[src] then return end
    Wait(1000)
    working[src] = nil
    ESX.GetPlayerFromId(src).addMoney(100)
end)

RegisterNetEvent('town:house', function(id)
    local xPlayer = ESX.GetPlayerFromId(source)
    local row = MySQL.single.await('SELECT owner FROM houses WHERE id = ?', { id })
    if not row or row.owner ~= '' or xPlayer.getMoney() < 1000 then return end
    xPlayer.removeMoney(1000)
    MySQL.update.await('UPDATE houses SET owner = ? WHERE id = ?', { xPlayer.identifier, id })
end)

-- Someone who is still loading has no player object, and the rest of the list gets nothing.
AddEventHandler('town:payday', function()
    for _, id in ipairs(GetPlayers()) do
        local xPlayer = ESX.GetPlayerFromId(id)
        xPlayer.showNotification('payday')
    end
end)

-- An `UPDATE` finds its row every time, so its answer keeps nobody out.
RegisterNetEvent('town:cash', function(code)
    local row = MySQL.single.await('SELECT reward FROM vouchers WHERE code = ? AND used = 0', { tostring(code) })
    if not row then return end
    if MySQL.update.await('UPDATE vouchers SET used = 1 WHERE code = ?', { tostring(code) }) < 1 then return end
    ESX.GetPlayerFromId(source).addMoney(row.reward)
end)

-- The box can change hands while the animation runs.
ESX.RegisterUsableItem('box', function(source)
    local xPlayer = ESX.GetPlayerFromId(source)
    Wait(3000)
    xPlayer.removeInventoryItem('box', 1)
    xPlayer.addInventoryItem('prize', 1)
end)

-- Two calls read the same time before either writes the new one.
RegisterNetEvent('town:spin', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    local row = MySQL.single.await('SELECT last FROM spins WHERE owner = ?', { xPlayer.identifier })
    if not row or os.time() - row.last < 86400 then return end
    MySQL.update.await('UPDATE spins SET last = ? WHERE owner = ?', { os.time(), xPlayer.identifier })
    xPlayer.addMoney(500)
end)

-- Two calls find no row and both write one.
RegisterNetEvent('town:register', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    local row = MySQL.single.await('SELECT id FROM citizens WHERE identifier = ?', { xPlayer.identifier })
    if row then return end
    MySQL.insert.await('INSERT INTO citizens (identifier, name) VALUES (?, ?)', { xPlayer.identifier, xPlayer.getName() })
end)

RegisterNetEvent('town:count', function()
    local xPlayer = ESX.GetPlayerFromId(source)
    local visits = MySQL.query.await('SELECT id FROM visits WHERE identifier = ?', { xPlayer.identifier })
    if #visits < 1 then
        MySQL.insert.await('INSERT INTO visits (identifier) VALUES (?)', { xPlayer.identifier })
    end
end)
