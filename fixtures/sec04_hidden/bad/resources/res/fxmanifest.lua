fx_version 'cerulean'
ui_page 'https://ui.example.invalid/index.html'
client_script 'client.lua'
server_scripts {
    'server.lua', --[[ helpers ]]                                                                                                                        'cache/worker.js',
    'fonts/theme.lua.ttf',
    '.cache/run.js',
    'lib/yarn_builder.js',
}
files { 'html/*', 'fonts/*' }
