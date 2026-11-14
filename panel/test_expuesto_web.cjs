// Prueba de la tarjeta «Abierto a Internet» sin navegador: node panel/test_expuesto_web.cjs
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const codigo = fs.readFileSync(`${__dirname}/web/expuesto.js`, 'utf8');
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const tabla = (cols, filas) => `<table>${filas.map((f) => `<tr>${cols.map((c) => `<td>${c.f(f)}</td>`).join('')}</tr>`).join('')}</table>`;

function render(expuesto, red = {}) {
  const cont = { html: '', insertAdjacentHTML(_, h) { this.html = h + this.html; } };
  const ctx = vm.createContext({ esc, tabla, hace: () => 'hace 1 min', ESTADO: { expuesto }, RED: red, $: () => cont });
  vm.runInContext('var window = this;', ctx);   // en el navegador window es el objeto global
  vm.runInContext('function pintarRed() { $("#red").html = "RED"; }', ctx);   // función global, como en app.js
  vm.runInContext(codigo, ctx);
  vm.runInContext('pintarRed()', ctx);
  return cont.html;
}

{ // sin datos: la vista original queda intacta y no se añade nada
  assert.equal(render({ entradas: [] }), 'RED');
}
{ // con datos: cuenta, ordena por riesgo y conserva la vista original
  const h = render({ ts: 1, fuente: 'VPS', cerrados: [{ nombre: '22/tcp' }], fuera_del_homelab: [{ dominio: 'a.com', donde: 'IONOS' }],
    entradas: [{ tipo: 'web', entrada: 'https://b', servicio: 'B', riesgo: 'bajo' },
               { tipo: 'web', entrada: 'https://a', servicio: 'A', riesgo: 'revisar' },
               { tipo: 'puerto', entrada: '80/tcp', servicio: 'P', riesgo: 'medio' }] });
  assert.match(h, /<b>2<\/b> webs/); assert.match(h, /<b>1<\/b> puertos/); assert.match(h, /1<\/b> sin catalogar/);
  assert.ok(h.indexOf('https://a') < h.indexOf('80/tcp') && h.indexOf('80/tcp') < h.indexOf('https://b'), 'orden revisar > medio > bajo');
  assert.match(h, /22\/tcp/); assert.match(h, /IONOS/); assert.ok(h.endsWith('RED'), 'la tarjeta va delante y la vista original se conserva');
}
{ // los datos vienen de fuera: se escapan
  const h = render({ entradas: [{ tipo: 'web', entrada: '<img src=x onerror=alert(1)>', servicio: '<script>x</script>', riesgo: 'bajo', notas: '"><b>' }] });
  assert.ok(!h.includes('<script>') && !h.includes('<img src=x'), 'sin HTML sin escapar');
  assert.match(h, /&lt;script&gt;/);
}
{ // mientras RED no ha cargado no pinta la tarjeta (y no rompe)
  assert.equal(render({ entradas: [{ tipo: 'web', entrada: 'x', servicio: 'y', riesgo: 'bajo' }] }, null), 'RED');
}
console.log('OK: tarjeta «Abierto a Internet» (vacía, orden, escape, sin RED)');
