-- SEC-04 negative fixture: what resources do legitimately.
local arrow = "\226\134\146\226\134\146"
local logo = LoadResourceFile(GetCurrentResourceName(), 'html/logo.png')
PerformHttpRequest('https://example.invalid/version', function(_, body) print(body, #logo, arrow) end)
