-- PERF-08 positive fixture: natives that get a vector or a text where OAL reads a number.
local ped = PlayerPedId()
local coords = GetEntityCoords(ped)
SetEntityCoords(ped, coords, false, false, false, false)

local function marker(at)
    local above = vector3(0.0, 0.0, 1.0) + at
    DrawMarker(1, above, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 255, 0, 0, 100, false, false, 2, false, nil, nil, false)
end

local AddBlipForCoord = AddBlipForCoord
RegisterNetEvent('res:blip', function(spot)
    local target = GetOffsetFromEntityInWorldCoords(ped, 0.0, 2.0, 0.0)
    local blip = AddBlipForCoord(target.xyz)
    marker(spot)

    SetBlipScale(blip, '0.8')
end)
