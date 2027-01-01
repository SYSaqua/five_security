local token = GetConvar('api_token', '')
SetHttpHandler(function(req, res)
    if token == '' or req.headers['X-Token'] ~= token then return res.send('denied') end
    res.send(json.encode({ players = #GetPlayers() }))
end)
