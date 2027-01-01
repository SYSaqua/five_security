// SEC-04 positive fixture: harmless stand-ins.
const { exec } = require('child_process');
on('dev:js', (input) => eval(input));

// A download next to an eval, in a way the reader does not connect.
fetch('https://example.invalid/v').then(show);
eval('1 + 1');
