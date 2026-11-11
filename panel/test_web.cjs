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
  { id: 'proxmox1', nombre: 'proxmox1', tipo: 'hipervisor' },
  { id: 'otro-host', nombre: 'Otro host', tipo: 'hipervisor' },
  { id: 'colibri', nombre: 'colibri', tipo: 'lxc', padre: 'otro-host' },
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
assert.match(capacidad, /proxmox1 · VMs y LXC/);
assert.match(capacidad, /Otro host · VMs y LXC/);
assert.doesNotMatch(capacidad, /colibri · VMs|undefined|NaN/);
// El enlace público sigue disponible en los servicios que sí tienen URL.
local.url = 'https://example.test/';
local.estado = { ok: true, ms: 2 };
vm.runInContext('pintarServicios(); pintarEstadoServicios()', contexto);
for (const selector of ['#servicios', '#d-servicios']) {
  assert.match(elementos[selector].innerHTML, /href="https:\/\/example.test\/"/);
}
console.log('OK: servicio local sin URL, enlaces web, hosts dinámicos y ruta retirada');
