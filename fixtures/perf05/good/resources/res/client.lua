-- Outside a loop it runs once.
local start = GetPlayerPed(-1)

CreateThread(function()
    while true do
        Wait(500)
        local ped = PlayerPedId()
        local distance = #(GetEntityCoords(ped) - vector3(0.0, 0.0, 0.0))
        if GetEntityModel(ped) == `mp_m_freemode_01` or GetEntityModel(ped) == GetHashKey(Config.Model) then
            print(distance, start)
        end
    end
end)
