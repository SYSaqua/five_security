CreateThread(function()
    while true do
        Wait(500)
        local ped = GetPlayerPed(-1)
        local distance = GetDistanceBetweenCoords(GetEntityCoords(ped), 0.0, 0.0, 0.0, true)
        if GetEntityModel(ped) == GetHashKey('mp_m_freemode_01') then
            print(distance)
        end
    end
end)
