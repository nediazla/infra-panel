// Pruebas de render sin navegador ni dependencias: node panel/test_web.cjs
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const codigo = fs.readFileSync(`${__dirname}/web/app.js`, 'utf8');
const elementos = {};
const contexto = vm.createContext({
  $: (s) => elementos[s] ||= { innerHTML: '' },
  ESTADO: { nodos: [], servicios: [] }, SVHIST: null,
  COLOR: { apagado: 'gray', ok: 'green' },
  icono: () => '', animarNumeros: () => {},
});
// Ejecutar las funciones reales de render con un DOM mínimo.
function cargar(desde, hasta) {
  const inicio = codigo.indexOf(desde);
  const fin = codigo.indexOf(hasta, inicio);
  assert.ok(inicio >= 0 && fin > inicio);
  vm.runInContext(codigo.slice(inicio, fin), contexto);
}
cargar('const esc =', 'function bytes');
cargar('function bytes(', 'function duracion(');
cargar('function saludServicio(', '// ---------- inicio');
cargar('const ARCO =', '// donut de alertas');
cargar('function vistaActual(', '// anima la entrada');
contexto.EN_TABLET = false;
contexto.location = { hash: '#procedimientos' };
assert.equal(vm.runInContext('vistaActual()', contexto), 'inicio');

const local = { id: 'ia', host: 'colibri', nombre: 'IA local (API 127.0.0.1:8000)' };
contexto.ESTADO.nodos = [
  { id: 'dl380', nombre: 'DL380', tipo: 'hipervisor', reporte: { proxmox: {
    almacenamiento: [{ nombre: 'local-lvm', usado: 25, total: 100 }],
  } } },
  { id: 'proxmox2', nombre: 'proxmox2', tipo: 'hipervisor' },
  { id: 'colibri', nombre: 'colibri', tipo: 'lxc', padre: 'proxmox2' },
];
contexto.ESTADO.servicios = [{ nombre: 'Local', servicios: [local] }];
vm.runInContext('pintarServicios(); pintarEstadoServicios(); pintarCapacidad()', contexto);
for (const selector of ['#servicios', '#d-servicios']) {
  const html = elementos[selector].innerHTML;
  assert.match(html, /IA local \(API 127\.0\.0\.1:8000\)/);
  assert.match(html, /Sin comprobación HTTP/);
  assert.doesNotMatch(html, /href=|Abrir ↗|undefined|NaN/);
}
const capacidad = elementos['#d-capacidad'].innerHTML;
assert.match(capacidad, /DL380 · VMs y LXC/);
assert.match(capacidad, /proxmox2 · VMs y LXC/);
assert.equal((capacidad.match(/class="m-et">[^<]* · VMs y LXC/g) || []).length, 2);
assert.doesNotMatch(capacidad, /colibri · VMs|undefined|NaN/);
// El enlace público sigue disponible en los servicios que sí tienen URL.
local.url = 'https://example.test/';
local.estado = { ok: true, ms: 2 };
vm.runInContext('pintarServicios(); pintarEstadoServicios()', contexto);
for (const selector of ['#servicios', '#d-servicios']) {
  assert.match(elementos[selector].innerHTML, /href="https:\/\/example.test\/"/);
}
console.log('OK: servicio local sin URL, enlaces web, hosts dinámicos y ruta retirada');

cargar('async function cargarGraficas(', 'function dibujar(');
contexto.horas = 1;
contexto.bits = String;
let datosGPU = [];
const seriesGPU = [];
contexto.api = async () => datosGPU;
contexto.dibujar = (_canvas, _datos, serie) => seriesGPU.push(serie);
(async () => {
  await contexto.cargarGraficas({ id: 'sin-gpu' });
  assert.equal(seriesGPU.length, 0);
  assert.match(elementos['#graficas'].innerHTML, /Aún no hay historial/);
  datosGPU = [{ t: 0, cpu: 0, gpu: 0, vram: 0, gpu_temp: 40, gpu_w: 20 }];
  await contexto.cargarGraficas({ id: 'work' });
  assert.equal(seriesGPU.map(s => s.t).join(','), 'CPU,GPU %,VRAM %,Temp GPU,Potencia GPU');
  assert.equal(seriesGPU.find(s => s.t === 'GPU %').max, 100);
  assert.equal(seriesGPU.find(s => s.t === 'VRAM %').max, 100);
  seriesGPU.length = 0;
  datosGPU = [{ t: 0, cpu: 0, gpu: null, vram: null, gpu_temp: null, gpu_w: null }];
  await contexto.cargarGraficas({ id: 'sin-gpu' });
  assert.equal(seriesGPU.map(s => s.t).join(','), 'CPU');
  console.log('OK: series GPU opcionales, ceros y límites porcentuales');
})().catch(error => { console.error(error); process.exitCode = 1; });

const tablaRedes = { innerHTML: '' };
const ctxRedes = vm.createContext({ window: {}, document: { querySelector: () => tablaRedes } });
vm.runInContext(fs.readFileSync(`${__dirname}/web/redes.js`, 'utf8'), ctxRedes);
ctxRedes.window.pintarRedes([{ nombre: '<img onerror="x">', vlan: 0, uso: 'A & B' }]);
assert.match(tablaRedes.innerHTML, /&lt;img/);
assert.doesNotMatch(tablaRedes.innerHTML, /<img/);
assert.match(tablaRedes.innerHTML, /<td>0<\/td>/);
assert.match(tablaRedes.innerHTML, /A &amp; B/);
ctxRedes.window.pintarRedes();
assert.match(tablaRedes.innerHTML, /No hay redes configuradas/);
