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

// Router del dashboard: interfaces físicas, ceros, datos ausentes y escape.
cargar('function pintarRouterInicio()', 'async function cargarPanorama()');
contexto.duracion = s => `${s} s`;
contexto.ESTADO.nodos = [{ id: 'router', snmp: { cpu: 99 } }];
vm.runInContext('pintarRouterInicio()', contexto);
assert.match(elementos['#d-router'].innerHTML, /Sin datos SNMP del router/);
contexto.ESTADO.nodos.push({ id: 'cisco-2901', snmp: {
  cpu: 0, mem: null, uptime: 0, temps: [52, 22, 27], puertos: [
    { nombre: 'Gi0/0', up: true, admin: true, alias: '<WAN>' },
    { nombre: 'Gi0/1', up: false, admin: false },
    { nombre: 'Gi0/0.20', up: true },
  ],
} });
vm.runInContext('pintarRouterInicio()', contexto);
let routerHTML = elementos['#d-router'].innerHTML;
assert.match(routerHTML, /1<small>\/ 2<\/small>/);
assert.match(routerHTML, /0<small>%<\/small>/);
assert.match(routerHTML, /0 s/);
assert.match(routerHTML, /52<small> °C<\/small>/);
assert.match(routerHTML, /&lt;WAN&gt;/);
assert.doesNotMatch(routerHTML, /Gi0\/0\.20|undefined|NaN|<WAN>/);
contexto.ESTADO.nodos[1].snmp = { error: '<fallo>' };
vm.runInContext('pintarRouterInicio()', contexto);
assert.match(elementos['#d-router'].innerHTML, /&lt;fallo&gt;/);
assert.doesNotMatch(elementos['#d-router'].innerHTML, /class="minis"/);
console.log('OK: router dashboard, interfaces físicas, ceros, ausencias y escape');

cargar('function pintarGpusInicio()', 'function pintarRouterInicio()');
cargar('function gpuEquipo(n)', 'function pintarTarjetas()');
contexto.hace = () => 'hace un momento';
contexto.horasDash = 24;
contexto.RANGOS_DASH = [[24, '24 h']];
contexto.PANORAMA = { hosts: { work: [{ gpu: 0, vram: 50 }, { gpu: 12, vram: 55 }] } };
contexto.sparkline = (datos, opciones) => `<svg class="spark" data-max="${opciones.max}">${datos.join(',')}</svg>`;
const gpuPrueba = { nombre: '<RTX>', util: 0, vram_usada: 6144, vram_total: 12288, temp: 44, watts: 22 };
contexto.ESTADO.nodos = [
  { id: 'work', reporte: { recibido: Date.now() / 1000, gpus: [gpuPrueba] } },
  { id: 'imac', reporte: { recibido: 1, gpus: [{ ...gpuPrueba, nombre: 'Radeon' }] } },
];
vm.runInContext('pintarGpusInicio()', contexto);
assert.match(elementos['#d-gpu-work'].innerHTML, /Lectura reciente/);
assert.match(elementos['#d-gpu-work'].innerHTML, /&lt;RTX&gt;/);
assert.match(elementos['#d-gpu-imac'].innerHTML, /Sin datos recientes/);
const tarjetaGPU = vm.runInContext('gpuEquipo(ESTADO.nodos[0])', contexto);
assert.equal((tarjetaGPU.match(/class="spark"/g) || []).length, 2);
assert.match(tarjetaGPU, /50%/);
assert.match(tarjetaGPU, /0%/);
assert.match(tarjetaGPU, /44 °C/);
assert.match(tarjetaGPU, /data-max="100"/);
assert.doesNotMatch(tarjetaGPU, /<RTX>|NaN|undefined/);
assert.match(vm.runInContext('gpuEquipo(ESTADO.nodos[1])', contexto), /Aún no hay historial/);
assert.equal(vm.runInContext('gpuEquipo({})', contexto), '');
console.log('OK: GPU portada y equipos, gráficas GPU/VRAM, ceros, escape y datos antiguos');

cargar('function diagnostico(', 'function pintarEstadoServicios(');
const T = 10000;
contexto.ESTADO = { ts: T, wazuh: { recibido: T - 100 }, nodos: [
  { id: 'web', nombre: 'web', agente: true, ping: { ok: true }, reporte: { recibido: T - 10 } },
  { id: 'roto', nombre: '<roto>', agente: true, ping: { ok: true }, reporte: { recibido: T - 600 } },
  { id: 'imac', nombre: 'imac', agente: true, ping: { ok: false }, reporte: { recibido: 1 } },
  { id: 'sw', nombre: 'Sw', ping: { ok: true }, snmp: { ts: T - 20 } },
  { id: 'r1', nombre: 'R1', ping: { ok: false }, snmp: { ts: T, error: 'sin respuesta SNMP' } },
  { id: 'dl', nombre: 'DL380', ping: { ok: true }, ilo_datos: { ts: T - 999 } },
] };
const diag = vm.runInContext(`diagnostico(ESTADO, ${T})`, contexto);
const de = (t) => Array.from(diag.filter((f) => f[1] === t), (f) => f[0]);
assert.deepEqual(de('Agentes'), ['critico', 'apagado']);
assert.deepEqual(de('SNMP'), ['ok', 'apagado']);
assert.deepEqual(de('iLO'), ['aviso']);
assert.deepEqual(de('Wazuh'), ['ok']);
contexto.Date = { now: () => T * 1000 };
vm.runInContext('pintarDiagnostico()', contexto);
assert.match(elementos['#d-diag'].innerHTML, /2 fuentes con fallo/);
assert.match(elementos['#d-diag'].innerHTML, /&lt;roto&gt;.*10 min/);
assert.doesNotMatch(elementos['#d-diag'].innerHTML, /<roto>|NaN|undefined/);
console.log('OK: diagnóstico de fuentes (agente roto vs apagado, SNMP, iLO viejo, Wazuh, escape)');

// Parches por riesgo (idea de Action1): cruce pendientes × vulnerabilidades y orden de equipos
cargar('function parchesConRiesgo(', 'function vistaActualizaciones(');
const pr = vm.runInContext(`parchesConRiesgo(["zlib", "openssl", "vim"], [["openssl", "3.0", "CVE-1", "High", 7.5, 3], ["curl", "8", "CVE-2", "Critical", 9.8, 1]])`, contexto);
assert.equal(JSON.stringify(pr.map((x) => x.p)), JSON.stringify(["openssl", "vim", "zlib"]));
assert.equal(pr[0].v[2], "CVE-1");
cargar('function filasRiesgo(', 'function pintarRiesgo(');
const fr = vm.runInContext(`filasRiesgo({ wazuh: { vulns: { a: { High: 5 }, b: { Critical: 1 } } }, nodos: [
  { id: "a" }, { id: "b" }, { id: "c", reporte: { actualizaciones: { reinicio: true } } }, { id: "d", reporte: { actualizaciones: { pendientes: 0 } } }] })`, contexto);
assert.equal(JSON.stringify(fr.map((f) => f.n.id)), JSON.stringify(["b", "a", "c"]));
console.log("riesgo OK");
