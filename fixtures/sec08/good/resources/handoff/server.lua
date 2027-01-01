-- The request goes to another resource, whose checks the rule cannot see.
SetHttpHandler(function(req, res)
    exports.router:handle(req, res)
end)
