-- esx_death keeps a local function named load; it runs no code.
local function load(src, player)
    return { src = src, player = player }
end

RegisterNetEvent('state:get', function(player)
    return load(source, player)
end)
