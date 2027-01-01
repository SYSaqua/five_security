-- Has to run every frame, and does.
CreateThread(function()
    while true do
        Wait(0)
        DisableControlAction(0, 37, true)
    end
end)

-- Adaptive sleep.
CreateThread(function()
    while true do
        local sleep = 1000
        if Near then
            sleep = 0
            DrawMarker(1, Near.x, Near.y, Near.z, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 255, 0, 0, 100)
        end
        Wait(sleep)
    end
end)

-- Ends once the result is there.
CreateThread(function()
    local handle = StartShapeTestLosProbe(0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 511, 0, 4)
    while true do
        Wait(0)
        local retval = GetShapeTestResult(handle)
        if retval ~= 1 then return end
    end
end)

-- A function of this file, which may draw.
CreateThread(function()
    while true do
        Wait(0)
        Tick()
    end
end)

function Tick()
    HideHudComponentThisFrame(14)
end

-- Sleeps half a second.
CreateThread(function()
    while true do
        Wait(500)
        SetPedConfigFlag(PlayerPedId(), 184, true)
    end
end)

-- Only while a page is open.
CreateThread(function()
    while Open do
        Wait(0)
        SetPedConfigFlag(PlayerPedId(), 184, true)
    end
end)
