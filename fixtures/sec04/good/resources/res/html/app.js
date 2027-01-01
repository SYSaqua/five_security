const f = new Function("return 1");
fetch('code.js').then((res) => res.text()).then(eval);
