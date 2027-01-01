-- Helpers of the next file: the value a client sent arrives here through a call.
function GiveMoney(id, amount)
    local xPlayer = ESX.GetPlayerFromId(id)
    xPlayer.addAccountMoney('bank', amount)
end

function Charge(id, price)
    local xPlayer = ESX.GetPlayerFromId(id)
    if xPlayer.getMoney() < price then return false end
    xPlayer.removeMoney(price)
    return true
end
