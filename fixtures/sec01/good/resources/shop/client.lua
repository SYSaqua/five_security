-- Client side: the server triggers this, so its parameters are no client values.
RegisterNetEvent('shop:paid', function(amount)
    ESX.PlayerData.money = amount
end)
