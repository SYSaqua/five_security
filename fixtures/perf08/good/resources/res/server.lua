RegisterNetEvent('res:jump', function()
    local spot = vec3(1.0, 2.0, 3.0)
    SetEntityCoords(GetPlayerPed(source), table.unpack(spot))
end)
