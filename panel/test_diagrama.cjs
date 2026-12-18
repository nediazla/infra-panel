// Pruebas de las funciones puras de la pestaña Diagrama: node panel/test_diagrama.cjs
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const codigo = fs.readFileSync(`${__dirname}/web/diagrama.js`, 'utf8');
const ctx = vm.createContext({});
vm.runInContext(codigo.slice(0, codigo.indexOf('// ---------- pintado')), ctx);
const redes = [
  { id: 'lan', nombre: 'LAN', cidr: '192.168.1.0/24', vlan: 1 },
  { id: 'lab2901', nombre: 'LAB', cidr: '10.20.0.0/24', vlan: 20 },
  { id: 'grande', nombre: 'Grande', cidr: '10.0.0.0/8' },
  { id: 'otra', nombre: 'Otra', cidr: '172.16.0.0/12' },
];
const r = (ip) => vm.runInContext(`dgRedDe(${JSON.stringify(ip)}, ${JSON.stringify(redes)})?.id ?? null`, ctx);
assert.equal(r('192.168.1.150'), 'lan');
assert.equal(r('10.20.0.10'), 'lab2901', 'gana la red más específica');
assert.equal(r('10.30.0.5'), 'grande');
assert.equal(r('8.8.8.8'), null);
assert.equal(r(undefined), null);
assert.equal(vm.runInContext(`dgPuerto("iLO · Gi3/0/22")`, ctx), 'Gi3/0/22');
assert.equal(vm.runInContext(`dgPuerto("Cobre Gi0/1 → Gi3/0/12 · VLAN 20")`, ctx), 'Gi3/0/12', 'el último puerto es el del switch');
assert.equal(vm.runInContext(`dgPuerto("WiFi")`, ctx), null);
assert.equal(vm.runInContext(`dgVel(1000)`, ctx), '1G');
assert.equal(vm.runInContext(`dgVel(100)`, ctx), '100M');
assert.ok(vm.runInContext(`dgGrosor(10000) > dgGrosor(1000) && dgGrosor(1000) > dgGrosor(100)`, ctx));
assert.equal(vm.runInContext(`dgColorRed(${JSON.stringify(redes[3])}, ${JSON.stringify(redes)})`, ctx), '#f0883e', 'red sin color propio: paleta por orden');
// puertos del switch: hijo por «enlace», subida al router y enlace extra físico por su etiqueta; Gi0/0 (gestión) fuera
const sw = { id: 'sw', padre: 'router', enlace: 'Gi3/0/16', snmp: { puertos: [
  { nombre: 'Gi0/0' }, { nombre: 'Gi3/0/4' }, { nombre: 'Gi3/0/16' }, { nombre: 'Gi3/0/20' }, { nombre: 'Gi3/1/1' }] } };
const nodos = [sw, { id: 'dl380', padre: 'sw', enlace: 'Gi3/0/20', enlace_vel: '1000' }, { id: 'router' }];
const enlaces = [{ a: 'dl380', b: 'sw', etiqueta: 'NIC 0 · Gi3/0/4 · VLAN 20', tipo: 'fisico', clase: 'vlan20' }, { a: 'vps', b: 'vpn', etiqueta: 'WireGuard' }];
const p = JSON.parse(vm.runInContext(`JSON.stringify(dgPuertosSwitch(${JSON.stringify(sw)}, ${JSON.stringify(nodos)}, ${JSON.stringify(enlaces)}))`, ctx));
assert.deepEqual(p.map((x) => x.nombre), ['Gi3/0/4', 'Gi3/0/16', 'Gi3/0/20', 'Gi3/1/1']);
assert.equal(p[0].con[0].id, 'dl380'); assert.equal(p[0].con[0].clase, 'vlan20');
assert.equal(p[1].con[0].id, 'router'); assert.ok(p[1].con[0].subida);
assert.equal(p[2].con[0].id, 'dl380');
assert.ok(p[3].sfp && !p[2].sfp);
console.log('test_diagrama: OK');
