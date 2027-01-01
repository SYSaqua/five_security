RegisterNetEvent('res:load', function()
    local src = source
    MySQL.prepare.await('INSERT INTO items (owner, name) VALUES (?, ?)', GetRows(src))

    -- A list written in the code.
    for _, name in ipairs({ 'users', 'items' }) do
        MySQL.scalar.await('SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_NAME = ?', { name })
    end

    -- A search: the query runs once.
    for i, bed in ipairs(Config.Beds) do
        if not bed.taken then
            MySQL.update('UPDATE beds SET taken = 1 WHERE id = ?', { i })
            return
        end
    end
end)

-- Pages through a table and ends.
CreateThread(function()
    local cursor = 0
    while true do
        local rows = MySQL.query.await('SELECT id FROM items WHERE id > ? ORDER BY id LIMIT 100', { cursor })
        if #rows == 0 then break end
        cursor = rows[#rows].id
        Wait(0)
    end
end)

local names = {}

local function name(id)
    if names[id] then return names[id] end
    names[id] = MySQL.scalar.await('SELECT name FROM users WHERE id = ?', { id })
    return names[id]
end

local steps = { 'one', 'two' }

local function apply(step)
    MySQL.query.await('CREATE INDEX a ON users (a)', { step })
end

for i = 1, #steps do apply(steps[i]) end
for _, step in ipairs(steps) do apply(step) end

AddEventHandler('list', function()
    for id in pairs(online) do print(name(id)) end
end)
