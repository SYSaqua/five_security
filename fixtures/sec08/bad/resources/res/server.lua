-- SEC-08 positive fixture: anyone who reaches the game port can trigger this.
SetHttpHandler(function(req, res)
    if req.path == '/announce' then
        ExecuteCommand('say hello')
    end
    res.send('ok')
end)
