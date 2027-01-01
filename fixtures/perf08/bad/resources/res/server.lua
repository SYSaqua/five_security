RegisterNetEvent('res:jump', function()
    SetEntityCoords(GetPlayerPed(source), vec3(1.0, 2.0, 3.0), false, false, false, false)
end)
