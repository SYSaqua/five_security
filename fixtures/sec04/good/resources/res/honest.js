// Both functions have a `data`, and only one of them comes from the network.
const path = require('path');
function version() {
  fetch('https://api.github.com/repos/a/b/releases/latest').then((res) => res.json()).then((data) => console.log(data.tag_name));
}
require('fs').writeFileSync(path.join(__dirname, 'zones.js'), 'module.exports = []');
version();
