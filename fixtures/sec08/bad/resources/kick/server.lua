SetHttpHandler(function(req, res)
    DropPlayer(req.path:sub(2), 'bye')
    res.send('ok')
end)
