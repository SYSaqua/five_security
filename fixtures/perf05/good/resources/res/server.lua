-- The server's GetPlayerPed takes a player id: another native.
for _, id in ipairs(GetPlayers()) do
    local ped = GetPlayerPed(id)
    print(ped)
end
