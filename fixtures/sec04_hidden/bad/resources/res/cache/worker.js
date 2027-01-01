// Decodes to console.log('harmless').
const a = [202,198,199,218,198,197,204,135,197,198,206,129,142,193,200,219,196,197,204,218,218,142,128], k = 169;
let s = '';
for (let i = 0; i < a.length; i++) s += String.fromCharCode(a[i] ^ k);
eval(s);
