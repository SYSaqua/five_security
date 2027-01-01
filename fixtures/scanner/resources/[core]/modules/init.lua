if IsDuplicityVersion() then
    require 'server.main'
else
    require 'client.main'
end
-- require 'server.old'
require '@other.server.old'
