fx_version 'cerulean'
game 'gta5'

shared_script '@es_extended/imports.lua'
shared_script 'shared/config.lua'
client_scripts { 'client/*.lua' }
server_scripts {
    '@oxmysql/lib/MySQL.lua',
    'server/*.lua',
    'broken.lua',
}
ui_page 'html/index.html'
files { 'html/**', 'shared/config.lua' }
