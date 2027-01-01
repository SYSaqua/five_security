CreateThread(function()
    while true do
        Wait(0)
        local coords = GetEntityCoords(PlayerPedId())
        TriggerServerEvent('res:position', coords)
        LocalPlayer.state:set('coords', coords, true)
        local data = exports.core:GetPlayerData()
        local vehicles = GetGamePool('CVehicle')
        SendNUIMessage({ coords = coords })
        DrawMarker(1, coords.x, coords.y, coords.z, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 255, 0, 0, 100)
    end
end)

local function help(text)
    TriggerEvent('hud:help', text)
end

CreateThread(function()
    while true do
        local sleep = 1000
        local objects = GetGamePool('CObject')
        local dist = #(GetEntityCoords(PlayerPedId()) - shop)
        if dist < 10.0 then
            sleep = 0
            DrawMarker(1, shop)
            if dist < 1.5 then
                help('open')
                if IsControlJustReleased(0, 38) then TriggerServerEvent('shop:open') end
            end
        end
        Wait(sleep)
    end
end)
