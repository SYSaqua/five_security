CreateThread(function()
    while true do
        Wait(5000)
        for _, id in ipairs(GetPlayers()) do
            CheckPlayer(id)
        end
    end
end)
