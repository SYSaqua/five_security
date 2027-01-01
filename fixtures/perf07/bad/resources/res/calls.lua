-- Every new call sends all of them to each colleague.
local calls = {}
RegisterNetEvent('res:call', function(text)
    table.insert(calls, { text = text })
    for _, xPlayer in pairs(ESX.GetExtendedPlayers('job', 'police')) do
        TriggerClientEvent('res:calls', xPlayer.source, calls)
    end
end)
