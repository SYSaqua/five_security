CreateThread(function()
    while true do
        Wait(0)
        local ped = PlayerPedId()
        if IsPedDeadOrDying(ped, true) then
            TriggerEvent('res:dead')
        end
    end
end)

CreateThread(function()
    while true do
        Wait(0)
        local coords = GetEntityCoords(PlayerPedId())
        for _, point in ipairs(Config.Points) do
            if #(coords - point) < 10.0 then
                DrawMarker(1, point.x, point.y, point.z, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 255, 0, 0, 100)
            end
        end
    end
end)

CreateThread(function()
    while true do
        Citizen.Wait(10)
        SetPedConfigFlag(PlayerPedId(), 184, true)
    end
end)
