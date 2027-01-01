-- SEC-02 positive fixture: admin actions any player can trigger.
RegisterNetEvent('admin:setgroup', function(group)
    local xPlayer = ESX.GetPlayerFromId(source)
    xPlayer.setGroup(group)
end)

RegisterNetEvent('admin:kick', function(target)
    DropPlayer(target, 'kicked')
end)

RegisterCommand('givecash', function(source, args)
    ESX.GetPlayerFromId(source).addMoney(tonumber(args[1]))
end, false)

QBCore.Commands.Add('giveitem', 'Give an item', {}, false, function(source, args)
    exports['qb-inventory']:AddItem(source, args[1], tonumber(args[2]))
end)

lib.callback.register('admin:ace', function(source, principal)
    lib.addAce(principal, 'command', true)
end)

-- The client names the position the distance is measured to.
RegisterNetEvent('shop:pickup', function(coords)
    if #(GetEntityCoords(GetPlayerPed(source)) - coords) > 3.0 then return end
    ESX.GetPlayerFromId(source).addInventoryItem('bread', 1)
end)

-- Suspicion: everybody's weather.
RegisterNetEvent('shop:weather', function(kind)
    GlobalState.weather = kind
end)

-- Suspicion: an own check the scanner cannot read.
RegisterNetEvent('shop:close', function(name)
    if not exports.guard:Allowed(source, name) then return end
    StopResource(name)
end)

-- `not a == b` compares a boolean with a text.
RegisterNetEvent('shop:reset', function()
    if not ESX.GetPlayerFromId(source).getGroup() == 'admin' then return end
    ResetShops()
end)

-- The boss of any company hires for any job.
RegisterNetEvent('shop:hire', function(target, job)
    local xPlayer = ESX.GetPlayerFromId(source)
    if xPlayer.job.grade_name ~= 'boss' then return end
    ESX.GetPlayerFromId(target).setJob(job, 0)
end)

RegisterNetEvent('admin:me', function()
    ExecuteCommand(('add_principal identifier.%s group.admin'):format(GetPlayerIdentifierByType(source, 'license')))
end)

-- The player who leaves is the one the client names.
local cache = {}
RegisterNetEvent('shop:load', function()
    cache[source] = { principal = 'identifier.' .. GetPlayerIdentifierByType(source, 'license'), group = 'group.mod' }
end)
RegisterNetEvent('shop:unload', function(target)
    local c = cache[target]
    if c then lib.removePrincipal(c.principal, c.group) end
end)

RegisterNetEvent('shop:mod', function()
    lib.addPrincipal('player.' .. source, 'group.mod')
end)
