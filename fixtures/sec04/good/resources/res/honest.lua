-- The same calls for what they are made for.
PerformHttpRequest(('https://api.steampowered.com/users?key=%s'):format(GetConvar('steam_webApiKey', '')), function() end)
PerformHttpRequest('https://discord.com/api/webhooks/0/none', function() end, 'POST', json.encode({ content = GetPlayerIdentifiers(1)[1] }))
PerformHttpRequest(Config.Url, function() end, 'POST', json.encode({ id = GetPlayerIdentifierByType(1, 'license') }))
SaveResourceFile(GetCurrentResourceName(), 'zones.lua', 'return {}', -1)
SaveResourceFile(cache.resource, 'zones.lua', 'return {}', -1)
SaveResourceFile('other', 'data.json', '{}', -1)
ExecuteCommand(('add_principal identifier.%s group.%s'):format(player.identifier, player.group))
if GetPlayerIdentifierByType(1, 'steam') == Config.Owner then print('hello') end
print(Decode('cHJpbnQoJ2hhcm1sZXNzJyktLTAwMDAwMDAw'))
print('a note far to the right')                                                                                                                                                                                                                                                                                                            -- hides nothing
