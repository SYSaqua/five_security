local model = `adder`
RequestModel(model)
while not HasModelLoaded(model) do
    Wait(0)
end

repeat Wait(100) until IsScreenFadedOut()

-- Not followed: LoadIt may wait inside.
while not HasModelLoaded(model) do
    LoadIt(model)
end

-- A `for` ends on its own.
for _ = 1, 10 do
    if HasModelLoaded(model) then break end
end

while not HasModelLoaded(model) do
    RequestModel(model)
    Citizen.Wait(0)
end
