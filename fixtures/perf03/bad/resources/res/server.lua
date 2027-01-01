CreateThread(function()
    while true do
        Wait(0)
        for _, id in ipairs(GetPlayers()) do
            CheckPlayer(id)
        end
    end
end)
