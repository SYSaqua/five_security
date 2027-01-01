local model = `adder`
RequestModel(model)
while not HasModelLoaded(model) do
    RequestModel(model)
end

repeat until IsScreenFadedOut()

CreateThread(function()
    local ped = PlayerPedId()
    while true do
        if NetworkHasControlOfEntity(ped) then break end
        NetworkRequestControlOfEntity(ped)
    end
end)
