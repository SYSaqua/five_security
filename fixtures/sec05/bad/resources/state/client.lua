-- Replicated from the client, so without sv_stateBagStrictMode a cheater picks the value.
LocalPlayer.state:set('isAdmin', true, true)
LocalPlayer.state:set('localOnly', true, false)
LocalPlayer.state:set('vip', true, true)
