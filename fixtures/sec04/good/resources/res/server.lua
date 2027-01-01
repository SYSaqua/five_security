-- SEC-04 negative fixture: code from the resource itself, a version check, an admin-only code runner.
local chunk = LoadResourceFile(GetCurrentResourceName(), 'module.lua')
load(chunk)()
load(LoadResourceFile('ox_lib', 'init.lua'))
load('return 1')

PerformHttpRequest('https://api.github.com/repos/overextended/ox_lib/releases/latest', function(status, body)
    local data = json.decode(body)
    print(data.tag_name)
end)

RegisterCommand('lua', function(source, args, raw)
    load(raw:sub(5))()
end, true)

PerformHttpRequest('http://127.0.0.1:30120/info.json', function() end)

RegisterNetEvent('log:write', function(name, text)
    SaveResourceFile(GetCurrentResourceName(), 'logs/' .. name .. '.json', json.encode(text), -1)
end)

-- Listing what runs here next to a version check, which sends nothing.
for i = 0, GetNumResources() - 1 do print(GetResourceByFindIndex(i)) end

-- A function of the resource that is only called `load`.
local store = {}
local function load(name) return store[name] end
RegisterNetEvent('store:get', function(name)
    TriggerClientEvent('store:got', source, load(name))
end)
