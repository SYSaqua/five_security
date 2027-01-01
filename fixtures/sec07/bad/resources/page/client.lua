RegisterNUICallback('trigger', function(data, cb)
    TriggerServerEvent(data.event, data.args)
    cb('ok')
end)

RegisterNUICallback('run', function(data, cb)
    load(data.code)()
    cb('ok')
end)

RegisterNUICallback('command', function(data, cb)
    ExecuteCommand(data.command)
    cb('ok')
end)
