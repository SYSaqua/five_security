while not ESX.IsPlayerLoaded() do end

function Query(sql, args)
    local rows, done = nil, false
    if GetResourceState('oxmysql') == 'started' then
        exports.oxmysql:query(sql, args, function(result)
            rows, done = result, true
        end)
    end
    repeat Wait(0) until done
    return rows
end
