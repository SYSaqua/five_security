-- SEC-03 positive fixture: queries glued from strings.
RegisterNetEvent('db:find', function(name)
    MySQL.query('SELECT * FROM users WHERE name = "' .. name .. '"')
end)

AddEventHandler('playerConnecting', function()
    local query = ("INSERT INTO seen (name) VALUES ('%s')"):format(GetPlayerName(source))
    exports.oxmysql:execute(query)
end)

local function prune(days)
    MySQL.Async.execute('DELETE FROM logs WHERE age > ' .. days)
end

-- Suspicion: a table instead of a text, which older database drivers write into the query.
RegisterNetEvent('db:redeem', function(code)
    MySQL.scalar('SELECT reward FROM codes WHERE code = ?', { code })
end)

-- Glued in a helper.
local function find(table, id)
    return MySQL.query.await('SELECT * FROM ' .. table .. ' WHERE id = ' .. id)
end
RegisterNetEvent('db:item', function(id)
    find('items', id)
end)

-- A number cannot break out of the query, so this is only bad style.
RegisterNetEvent('db:count', function(id)
    id = tonumber(id)
    if not id then return end
    MySQL.query('SELECT * FROM items WHERE id = ' .. id)
end)
