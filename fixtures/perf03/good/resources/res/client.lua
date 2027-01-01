-- Sends only on a change.
CreateThread(function()
    local last
    while true do
        Wait(0)
        local coords = GetEntityCoords(PlayerPedId())
        if coords ~= last then
            TriggerServerEvent('res:position', coords)
            last = coords
        end
        DrawMarker(1, coords.x, coords.y, coords.z, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 255, 0, 0, 100)
    end
end)

-- Once a second.
CreateThread(function()
    while true do
        Wait(1000)
        TriggerServerEvent('res:alive')
        local data = exports.core:GetPlayerData()
    end
end)

-- Ends after the first turn.
CreateThread(function()
    while ESX == nil do
        ESX = exports.es_extended:getSharedObject()
        Wait(0)
    end
end)

CreateThread(function()
    while true do
        local sleep = 1000
        local dist = #(GetEntityCoords(PlayerPedId()) - shop)
        if dist < 10.0 then
            sleep = 0
            DrawMarker(1, shop)
            if dist < 1.5 and not shown then
                shown = true
                TriggerEvent('hud:help', 'open')
            end
            if dist < 0.5 then
                TriggerServerEvent('shop:enter')
                Wait(2000)
            end
        end
        if dist > 50.0 then TriggerEvent('shop:left') end
        Wait(sleep)
    end
end)
