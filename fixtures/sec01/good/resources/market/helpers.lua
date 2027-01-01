function GiveMoney(id, amount)
    ESX.GetPlayerFromId(id).addAccountMoney('bank', amount)
end

function Clamp(n, low, high)
    return math.max(low, math.min(n, high))
end

function IsAdmin(id)
    return IsPlayerAceAllowed(id, 'command.market')
end

function Known(name)
    for key in pairs(Config.Items) do
        if key == name then return true end
    end
    return false
end
