CreateThread(function()
    while not ESX.IsPlayerLoaded() do
        Wait(100)
    end
end)

CreateThread(function()
    repeat Wait(0) until started
    MySQL.query('SELECT 1', {}, function(result) rows = result end)
end)
