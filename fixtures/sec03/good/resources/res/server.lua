-- SEC-03 negative fixture: parameters, and strings glued from constants only.
local TABLE = 'users'
local select = 'SELECT * FROM ' .. TABLE

RegisterNetEvent('db:find', function(name)
    local own = GetPlayerName(source)
    MySQL.query('SELECT * FROM users WHERE name = ?', { name })
    MySQL.query(select .. ' WHERE name = ?', { name })
    MySQL.query.await(('SELECT * FROM `%s` WHERE name = ?'):format(TABLE), { name })
    exports.oxmysql:execute('UPDATE users SET seen = NOW() WHERE name = @name', { ['@name'] = own })
end)

RegisterNetEvent('db:redeem', function(code)
    if type(code) ~= 'string' then return end
    MySQL.scalar('SELECT reward FROM codes WHERE code = ?', { code })
end)

-- Names and a list of placeholders, no values.
local function rows(name, ids)
    local marks = {}
    for i = 1, #ids do marks[i] = '?' end
    return MySQL.query.await(('SELECT * FROM `%s` WHERE id IN (%s)'):format(name, table.concat(marks, ',')), ids)
end
exports('rows', rows)
