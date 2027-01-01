RegisterNetEvent('res:load', function()
    local src = source
    for _, item in ipairs(GetItems(src)) do
        MySQL.insert.await('INSERT INTO items (owner, name) VALUES (?, ?)', { src, item })
    end
end)

CreateThread(function()
    while true do
        Wait(0)
        MySQL.query('SELECT 1')
    end
end)

local function save(id)
    if not id then return end
    if legacy then
        exports['mysql-async']:mysql_execute('UPDATE users SET a = 1 WHERE id = @id', { ['@id'] = id })
    else
        MySQL.update('UPDATE users SET a = 1 WHERE id = ?', { id })
    end
end

function Tools:Each(list, run)
    for k, v in pairs(list) do run(k, v) end
end

AddEventHandler('txAdmin:events:serverShuttingDown', function()
    for id in pairs(cache) do save(id) end
    Tools:Each(cache, function(id)
        MySQL.update('UPDATE users SET b = 1 WHERE id = ?', { id })
    end)
end)
