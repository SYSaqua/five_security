-- PERF-08 counterexample: every native gets the numbers it reads.
local ped = PlayerPedId()
local coords = GetEntityCoords(ped)
SetEntityCoords(ped, coords.x, coords.y, coords.z, false, false, false, false)

-- Another variable of the same name, and one that is a number by then.
local function jump(coords)
    SetEntityCoords(ped, coords, false, false, false, false)
end
local height = GetEntityCoords(ped)
height = height.z
SetEntityCoords(ped, coords.x, coords.y, height, false, false, false, false)

-- A hash may be a text, and a length is a number.
GiveWeaponToPed(ped, 'WEAPON_PISTOL', #(coords - vector3(0.0, 0.0, 0.0)), false, true)

-- The script's own function, not the native.
local function AddBlipForCoord(at)
    return at
end
AddBlipForCoord(coords)
