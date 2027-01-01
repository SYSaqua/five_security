local events = { open = 'garage:open', close = 'garage:close' }

RegisterNUICallback('trigger', function(data, cb)
    local event = events[data.event]
    if event then TriggerServerEvent(event, data.args) end
    if data.kind == 'open' or data.kind == 'close' then
        TriggerServerEvent('garage:' .. data.kind, data.args)
    end
    cb('ok')
end)

RegisterNUICallback('command', function(data, cb)
    if data.command == 'help' or data.command == 'report' then ExecuteCommand(data.command) end
    ExecuteCommand('e ' .. data.emote)
    cb('ok')
end)
