-- SEC-02 negative fixture: the same actions behind a permission check, on the sender only, or fixed.
RegisterNetEvent('admin:kick', function(target)
    if not IsPlayerAceAllowed(source, 'command.kick') then return end
    DropPlayer(target, 'kicked')
end)

RegisterNetEvent('admin:menu', function(target)
    if not DoesPlayerHavePermission(source, 'player.kick') then return end
    DropPlayer(target, 'kicked')
end)

RegisterNetEvent('ac:detected', function()
    DropPlayer(source, 'cheating')
end)

RegisterCommand('givecash', function(source, args)
    ESX.GetPlayerFromId(source).addMoney(tonumber(args[1]))
end, true)

ESX.RegisterCommand('setjob', 'admin', function(xPlayer, args)
    xPlayer.setJob(args.job, args.grade)
end)

RegisterCommand('daily', function(source)
    ESX.GetPlayerFromId(source).addMoney(500)
end)

RegisterCommand('buy', function(source, args)
    local xPlayer = ESX.GetPlayerFromId(source)
    xPlayer.removeMoney(100)
    xPlayer.addInventoryItem(args[1], 1)
end)

RegisterCommand('announce', function(source, args)
    if source ~= 0 then return end
    ExecuteCommand('say ' .. args[1])
end)

lib.addCommand('heal', { restricted = 'group.admin' }, function(source, args)
    TriggerClientEvent('hospital:client:HealInjuries', args.target, 'full')
end)

-- The position is the client's, but it also has to be near one of the server.
local field = vector3(1.0, 2.0, 3.0)
RegisterNetEvent('shop:pickup', function(coords)
    local own = GetEntityCoords(GetPlayerPed(source))
    if #(own - coords) > 3.0 or #(own - field) > 50.0 then return end
    ESX.GetPlayerFromId(source).addInventoryItem('bread', 1)
end)

RegisterNetEvent('shop:reset', function()
    if not (ESX.GetPlayerFromId(source).getGroup() == 'admin') then return end
    ResetShops()
end)

RegisterNetEvent('shop:hire', function(target, job)
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.job.grade_name ~= 'boss' or job ~= xPlayer.job.name then return end
    ESX.GetPlayerFromId(target).setJob(job, 0)
end)

RegisterNetEvent('shop:setjob', function(target, job)
    if ESX.GetPlayerFromId(source).getGroup() ~= 'admin' then return end
    ESX.GetPlayerFromId(target).setJob(job, 0)
end)

-- Each player gets the group the database has for them.
RegisterNetEvent('shop:joined', function()
    local license = GetPlayerIdentifierByType(source, 'license')
    local group = 'user'
    local row = MySQL.single.await('SELECT `group` FROM users WHERE identifier = ?', { license })
    if row then group = row.group end
    ExecuteCommand(('add_principal identifier.%s group.%s'):format(license, group))
end)

-- Throws out the cheater, whom the cheater cannot choose.
local bags = {}
RegisterNetEvent('shop:internal', function(slot)
    local bag = bags[source]
    if bag and bag.slot ~= slot then DropPlayer(bag.owner, 'Internal event') end
end)

-- The database is ready: the groups get what is stored for them, whoever calls.
local color = '#00E699'
RegisterNetEvent('shop:accent', function(value)
    if not IsPlayerAceAllowed(source, 'shop.accent') then return end
    color = value
end)
RegisterNetEvent('shop:ready', function()
    for _, row in ipairs(MySQL.query.await('SELECT name, ace FROM shop_groups')) do
        lib.removeAce('group.' .. row.name, 'shop.open')
        lib.addAce('group.' .. row.name, row.ace, true)
    end
    SetConvarReplicated('shop:color', color)
end)
