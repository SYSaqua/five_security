-- Only the machine itself may ask.
SetHttpHandler(function(req, res)
    if not req.address:find('^127%.0%.0%.1:') then return res.send('denied') end
    DropPlayer(req.path:sub(2), 'bye')
    res.send('ok')
end)
