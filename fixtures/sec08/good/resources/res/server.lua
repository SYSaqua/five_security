-- SEC-08 negative fixture: a token in a header, checked against a private convar.
SetHttpHandler(function(req, res)
    if req.headers['Authorization'] ~= ('Bearer ' .. GetConvar('api_token', '')) then
        return res.send('denied')
    end
    ExecuteCommand('say hello')
    res.send('ok')
end)
