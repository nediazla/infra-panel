"use strict";

// ---------- utilidades ----------
const $ = (s, el = document) => el.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const pct = (a, b) => (b ? (100 * a) / b : 0);
function bytes(n) {
  if (n == null) return "–";
  const u = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1024 && i < u.length - 1) { n /= 1024; i++; }
  return `${n.toFixed(n >= 100 || i === 0 ? 0 : 1)} ${u[i]}`;
}
function bits(bps) {
  if (bps == null) return "–";
  let n = bps * 8, i = 0;
  const u = ["b/s", "Kb/s", "Mb/s", "Gb/s"];
  while (n >= 1000 && i < u.length - 1) { n /= 1000; i++; }
  return `${n.toFixed(n >= 100 || i === 0 ? 0 : 1)} ${u[i]}`;
}
function duracion(s) {
  if (s == null) return "–";
  const d = Math.floor(s / 86400), h = Math.floor((s % 86400) / 3600), m = Math.floor((s % 3600) / 60);
  return d ? `${d}d ${h}h` : h ? `${h}h ${m}m` : `${m}m`;
}
function hace(ts) {
  const s = Math.max(0, Date.now() / 1000 - ts);
  return s < 60 ? `hace ${Math.round(s)} s` : s < 3600 ? `hace ${Math.round(s / 60)} min` : `hace ${duracion(s)}`;
}
const nivelUso = (v) => (v >= 90 ? "critico" : v >= 75 ? "aviso" : "");
const COLOR = { ok: "var(--ok)", aviso: "var(--aviso)", critico: "var(--critico)", apagado: "var(--apagado)", info: "var(--info)" };
const NOMBRE_SALUD = { ok: "OK", aviso: "Aviso", critico: "Crítico", apagado: "Apagado" };

// iconos de línea 24x24
const VIRT = new Set(["internet", "wifi", "vswitch"]);
const ICONOS = {
  internet: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/>',
  router: '<rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 16.5h.01M11 16.5h.01M8 13l-2-6M16 13l2-6M9.5 7.5a3.5 3.5 0 0 1 5 0"/>',
  switch: '<rect x="2" y="7" width="20" height="10" rx="2"/><path d="M6 11h1M9 11h1M12 11h1M15 11h1M18 11h1M6 14h12"/>',
  vswitch: '<rect x="2" y="7" width="20" height="10" rx="2" stroke-dasharray="3 2"/><path d="M6 12h12M9 9.5 6 12l3 2.5M15 9.5l3 2.5-3 2.5"/>',
  hipervisor: '<rect x="3" y="3" width="18" height="6" rx="1.5"/><rect x="3" y="10" width="18" height="6" rx="1.5"/><path d="M7 6h.01M7 13h.01M8 20h8M12 16v4"/>',
  servidor: '<rect x="3" y="4" width="18" height="7" rx="1.5"/><rect x="3" y="13" width="18" height="7" rx="1.5"/><path d="M7 7.5h.01M7 16.5h.01"/>',
  docker: '<rect x="3" y="11" width="18" height="8" rx="2"/><path d="M6 11V8h3v3M10 11V8h3v3M14 11V8h3v3M10 7V4h3v3M7 15h.01"/>',
  vm: '<rect x="4" y="4" width="16" height="16" rx="2" stroke-dasharray="3 2"/><rect x="8" y="8" width="8" height="8" rx="1"/>',
  lxc: '<path d="M12 3l8 4.5v9L12 21l-8-4.5v-9z"/><path d="M4 7.5l8 4.5 8-4.5M12 12v9"/>',
  pc: '<rect x="3" y="4" width="18" height="12" rx="2"/><path d="M8 20h8M12 16v4"/>',
  wifi: '<path d="M2 9a15 15 0 0 1 20 0M5 12.5a10 10 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0"/><circle cx="12" cy="19.5" r="1"/>',
  extensor: '<rect x="7" y="9" width="10" height="12" rx="2"/><path d="M10 13h4M4 6a11 11 0 0 1 16 0M7 8.5a6.5 6.5 0 0 1 10 0"/>',
  movil: '<rect x="7" y="2.5" width="10" height="19" rx="2.5"/><path d="M11 18.5h2"/>',
  iot: '<rect x="7" y="7" width="10" height="10" rx="2"/><path d="M10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4"/>',
  desconocido: '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.5a2.5 2.5 0 1 1 3.5 2.3c-.6.3-1 .8-1 1.5V14M12 17h.01"/>',
  casa: '<path d="M3 11l9-7 9 7M5 10v10h14V10M10 20v-6h4v6"/>',
  carpeta: '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
  nube: '<path d="M7 18a4.5 4.5 0 0 1-.5-9A6 6 0 0 1 18 8.5a4 4 0 0 1-1 9.5z"/>',
  descarga: '<path d="M12 4v11M7 10l5 5 5-5M5 20h14"/>',
  escudo: '<path d="M12 3l8 3v6c0 4.5-3.4 8.3-8 9-4.6-.7-8-4.5-8-9V6z"/><path d="M9 12l2 2 4-4"/>',
  flujo: '<circle cx="5" cy="6" r="2.5"/><circle cx="19" cy="6" r="2.5"/><circle cx="12" cy="18" r="2.5"/><path d="M7.5 6h9M6.5 8.2l4.2 7.6M17.5 8.2l-4.2 7.6"/>',
  externo: '<path d="M7 18a4.5 4.5 0 0 1-.5-9A6 6 0 0 1 18 8.5a4 4 0 0 1-1 9.5z"/><path d="M10 13h4"/>',
};
const icono = (t, cls = "icono") =>
  `<svg class="${cls}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${ICONOS[t] || ICONOS.servidor}</svg>`;

// ---------- estado ----------
let ESTADO = null;
let seleccionado = null, pestana = "resumen", horas = 24, filtro = "todos";
const busquedas = {};

async function api(ruta, opts) {
  const r = await fetch(ruta, opts);
  if (r.status === 401) { $("#usuario").hidden = !(await r.json()).multiusuario; mostrarLogin(); throw new Error("sesion"); }
  return r.json();
}

// métricas resumidas de un nodo (agente, VM sin agente o switch por SNMP)
function metricas(n) {
  const r = n.reporte;
  if (r && n.online) {
    const raiz = r.discos.find((d) => d.punto === "/") || r.discos[0];
    return { cpu: r.cpu, ram: pct(r.memoria.usada, r.memoria.total), disco: raiz ? pct(raiz.usado, raiz.total) : null };
  }
  if (n.vm) return { cpu: n.vm.cpu, ram: pct(n.vm.mem, n.vm.mem_total), disco: null };
  if (n.snmp && n.snmp.cpu != null) return { cpu: n.snmp.cpu, ram: n.snmp.mem, disco: null };
  return null;
}

function subtitulo(n) {
  const r = n.reporte;
  if (VIRT.has(n.tipo)) return n.red || "";
  if (n.sin_agente && !n.ip) return `VM ${n.vm.vmid} · sin agente`;
  return n.ip || r?.ips?.[0]?.ip?.split("/")[0] || "";
}

// ---------- topología ----------
// Estilo "network diagram": equipos en 3D isométrico (una forma por tipo), cableado en ángulo recto con puertos
// y una luz que viaja por cada cable activo (más rápida con más tráfico). Se repinta cada 5 s: las animaciones
// arrancan con un desfase sacado del reloj, así siguen donde iban en vez de volver al principio.
const W = 150, H = 118, GX = 80, GY = 120;   // huecos amplios: los enlaces extra van por carriles en ellos
const ICO_Y = 64;   // la base del dibujo 3D; debajo va la etiqueta
const TIPO_COLOR = { router: "#ef4444", switch: "#3b82f6", vswitch: "#6366f1", hipervisor: "#8b5cf6", servidor: "#a855f7",
  vm: "#06b6d4", lxc: "#10b981", pc: "#64748b", extensor: "#f59e0b", wifi: "#f59e0b", iot: "#f97316",
  externo: "#38bdf8", internet: "#38bdf8", movil: "#ec4899", desconocido: "#64748b" };

function layout(nodos) {
  const porId = Object.fromEntries(nodos.map((n) => [n.id, n]));
  const hijos = {};
  const raices = [];
  const ORDEN = { router: 0, switch: 1, vswitch: 1.5, hipervisor: 2, servidor: 3, vm: 4, wifi: 5, extensor: 6, pc: 7, movil: 7.5, iot: 8, desconocido: 9, externo: 10 };
  for (const n of nodos) {
    if (n.padre && porId[n.padre]) (hijos[n.padre] ||= []).push(n);
    else raices.push(n);
  }
  for (const k in hijos) hijos[k].sort((a, b) => (ORDEN[a.tipo] ?? 9) - (ORDEN[b.tipo] ?? 9) || a.nombre.localeCompare(b.nombre));
  const pos = {};
  let x = 0, prof = 0, abajo = 0;
  const S = 22; // sangría de la rejilla (deja sitio a la línea troncal)
  function colocar(n, d) {
    prof = Math.max(prof, d);
    const hs = hijos[n.id] || [];
    const y = d * (H + GY);
    abajo = Math.max(abajo, y + H);
    if (!hs.length) { pos[n.id] = { x, y }; x += W + GX; return; }
    // muchas hojas bajo un mismo nodo: en rejilla en vez de una fila infinita
    const hojas = hs.filter((h) => !(hijos[h.id] || []).length);
    const rejilla = hojas.length > 2;   // en isométrico los grupos en rejilla quedan como un rack en el suelo
    (rejilla ? hs.filter((h) => !hojas.includes(h)) : hs).forEach((h) => colocar(h, d + 1));
    if (rejilla) {
      const cols = Math.ceil(Math.sqrt(hojas.length)), y0 = (d + 1) * (H + GY);
      hojas.forEach((h, i) => {
        const cx = x + (i % cols) * (W + GX + S), fy = y0 + Math.floor(i / cols) * (H + 44);
        pos[h.id] = { x: cx + S, y: fy, tronco: cx + 4, y0 };
        abajo = Math.max(abajo, fy + H);
      });
      prof = Math.max(prof, d + 1);
      x += cols * (W + GX + S);
    }
    const xs = hs.map((h) => pos[h.id].x);
    pos[n.id] = { x: (Math.min(...xs) + Math.max(...xs)) / 2, y };
  }
  raices.forEach((r) => colocar(r, 0));
  return { pos, ancho: Math.max(x - GX, W), alto: abajo, porId };
}

// ---- dibujo 3D (piezas tomadas de la demo nd2tech.com/demos/infraestructura) ----
function tono(hex, f) {   // f > 0 aclara hacia blanco, f < 0 oscurece hacia negro
  const n = parseInt(hex.slice(1), 16), c = [n >> 16, (n >> 8) & 255, n & 255];
  return "#" + c.map((v) => Math.round(f > 0 ? v + (255 - v) * f : v * (1 + f)).toString(16).padStart(2, "0")).join("");
}
const pt = (p) => p.map((v) => v.toFixed(1)).join(",");
// suelo isométrico: el layout plano (x = hermanos, y = profundidad) se aprieta con .7/.75 y se proyecta
const ISO = (x, y, z = 0) => [(x * .7 - y * .75) * .866, (x * .7 + y * .75) * .5 - z];
// caja isométrica con la esquina delantera inferior en F; sx hacia la derecha, sy hacia la izquierda, sz de alto
function caja(F, sx, sy, sz, col, extra = "") {
  const R = [.866, -.5], L = [-.866, -.5];
  const Rb = [F[0] + R[0] * sx, F[1] + R[1] * sx], Lb = [F[0] + L[0] * sy, F[1] + L[1] * sy];
  const Bk = [Rb[0] + Lb[0] - F[0], Rb[1] + Lb[1] - F[1]], up = (p) => [p[0], p[1] - sz];
  const Ft = up(F), Rt = up(Rb), Lt = up(Lb), Bt = up(Bk);
  return `<polygon points="${pt(F)} ${pt(Lb)} ${pt(Lt)} ${pt(Ft)}" fill="${tono(col, -.12)}"/>
    <polygon points="${pt(F)} ${pt(Rb)} ${pt(Rt)} ${pt(Ft)}" fill="${tono(col, -.38)}"/>
    <polygon points="${pt(Ft)} ${pt(Rt)} ${pt(Bt)} ${pt(Lt)}" fill="${tono(col, .22)}"/>
    <polyline points="${pt(Lt)} ${pt(Ft)} ${pt(Rt)}" fill="none" stroke="${tono(col, .55)}" stroke-width=".9" opacity=".8"/>
    ${extra.replace(/\{top\}/g, `matrix(.866,-.5,-.866,-.5,${pt(Ft)})`).replace(/\{der\}/g, `matrix(.866,-.5,0,-1,${pt(F)})`).replace(/\{izq\}/g, `matrix(-.866,-.5,0,-1,${pt(F)})`)}`;
}
const cajaC = (cx, cy, sx, sy, sz, col, extra) => caja([cx - .433 * (sx - sy), cy + .25 * (sx + sy)], sx, sy, sz, col, extra);   // centrada en el suelo
const flechas = (sx, sy) => {
  const cx = sx / 2, cy = sy / 2, a = Math.min(sx, sy) * .3;
  return `<g transform="{top}" stroke="#fff" stroke-width="2" fill="none" opacity=".9"><path d="M${cx - a},${cy}H${cx + a}M${cx + a - 3.5},${cy - 3.5}L${cx + a},${cy}L${cx + a - 3.5},${cy + 3.5}M${cx - a + 3.5},${cy - 3.5}L${cx - a},${cy}L${cx - a + 3.5},${cy + 3.5}"/></g>`;
};
// alto del dibujo por tipo: la etiqueta va encima
const ALTO = { internet: 64, externo: 64, router: 34, switch: 26, vswitch: 22, hipervisor: 92, servidor: 66, vm: 50, lxc: 40, pc: 52, movil: 34, wifi: 34, extensor: 34, iot: 24, desconocido: 26 };
function dispositivo(n, cx, cy, salud, fase) {
  const t = n.tipo, col = TIPO_COLOR[t] || TIPO_COLOR.desconocido;
  const led = (x, y, r = 1.8) => `<circle cx="${x}" cy="${y}" r="${r}" fill="${COLOR[salud] || COLOR.apagado}" class="led" style="animation-delay:${fase(1.6)}s"/>`;
  if (t === "internet" || t === "externo") {
    const y = cy - 22;
    return `<path d="M${cx - 44},${y + 10} a17,17 0 0 1 8,-31 a22,22 0 0 1 40,-8 a17,17 0 0 1 27,16 a14,14 0 0 1 -5,23 z" fill="${tono(col, .82)}" stroke="${col}" stroke-width="2"/>
      <path d="M${cx - 18},${y - 6}h36M${cx - 10},${y + 1}h20" stroke="${col}" stroke-width="2.4" opacity=".7"/>`;
  }
  if (t === "router") {
    const rx = 25, ry = 12.5, h = 17, top = cy - h;
    return `<path d="M${cx - rx},${top} v${h} a${rx},${ry} 0 0 0 ${2 * rx},0 v${-h}" fill="${tono(col, -.3)}"/>
      <path d="M${cx},${top + ry} v${h}" stroke="${tono(col, -.5)}" stroke-width="${rx}" opacity=".3"/>
      <ellipse cx="${cx}" cy="${top}" rx="${rx}" ry="${ry}" fill="${tono(col, .2)}" stroke="${tono(col, .55)}"/>
      <g stroke="#fff" stroke-width="2" fill="none" opacity=".92"><path d="M${cx - 14},${top}h28M${cx + 10},${top - 3}l4,3l-4,3M${cx - 10},${top - 3}l-4,3l4,3"/><path d="M${cx - 5},${top - 6}l10,12" opacity=".7"/></g>`;
  }
  if (t === "switch" || t === "vswitch") {
    const grande = t === "switch", sx = grande ? 66 : 56, sy = 34, sz = grande ? 16 : 11;
    const p = Array.from({ length: 10 }, (_, i) => `<rect x="${5 + i * 5.4}" y="${sz * .3}" width="3.6" height="${sz * .4}" fill="${tono(col, -.75)}"/>`).join("");
    return cajaC(cx, cy, sx, sy, sz, col, flechas(sx, sy) + `<g transform="{der}">${p}${led(sx - 5, sz * .5)}</g>`)
      + (t === "vswitch" ? `<text x="${cx}" y="${cy + 26}" class="v-mark" text-anchor="middle">virtual</text>` : "");
  }
  if (t === "hipervisor") {   // rack alto con ranuras y LEDs (el "core" de la demo)
    const c = "#334155", sx = 42, sy = 42, sz = 86;
    const ranuras = Array.from({ length: 9 }, (_, i) => `<rect x="4" y="${8 + i * 8.4}" width="${sx - 8}" height="5" rx="1" fill="${tono(c, -.6)}"/><rect x="${sx - 12}" y="${9.5 + i * 8.4}" width="5" height="2" fill="${COLOR[salud] || COLOR.apagado}" class="led" style="animation-delay:${(fase(1.6) + i * .17).toFixed(2)}s"/>`).join("");
    return cajaC(cx, cy, sx, sy, sz, c, `<g transform="{der}">${ranuras}</g><g transform="{izq}"><rect x="6" y="${sz - 18}" width="${sy - 12}" height="10" rx="2" fill="${tono(col, -.45)}"/><rect x="9" y="${sz - 15}" width="${sy - 18}" height="4" fill="${tono(col, .35)}" opacity=".85"/></g>` + flechas(sx, sy));
  }
  if (t === "servidor" || t === "vm" || t === "lxc") {   // torre; VM y LXC más bajas
    const sx = t === "servidor" ? 30 : 24, sy = t === "servidor" ? 38 : 28, sz = t === "servidor" ? 58 : t === "vm" ? 42 : 32;
    const r = Array.from({ length: Math.floor((sz - 12) / 9) }, (_, i) => `<rect x="4" y="${10 + i * 9}" width="${sy - 14}" height="4" rx="1" fill="${tono(col, -.65)}"/>`).join("");
    return cajaC(cx, cy, sx, sy, sz, col, `<g transform="{izq}">${r}${led(sy - 6, sz - 7, 2)}</g><g transform="{der}"><rect x="4" y="7" width="${sx - 8}" height="${sz - 14}" rx="2" fill="${tono(col, -.5)}" opacity=".35" ${t === "lxc" ? 'stroke="#fff" stroke-dasharray="3 2" stroke-opacity=".6"' : ""}/></g>`);
  }
  if (t === "wifi" || t === "extensor") {
    return `<ellipse cx="${cx}" cy="${cy}" rx="17" ry="8.5" fill="${tono(col, -.35)}"/><rect x="${cx - 17}" y="${cy - 6}" width="34" height="6" fill="${tono(col, -.35)}"/>
      <ellipse cx="${cx}" cy="${cy - 6}" rx="17" ry="8.5" fill="${tono(col, .25)}" stroke="${tono(col, .55)}"/><circle cx="${cx}" cy="${cy - 6}" r="2.4" fill="${COLOR[salud] || "#fff"}"/>
      <g class="ondas">${[12, 19, 26].map((r, i) => `<path d="M${cx - r * .75},${cy - 16 - r * .35} a${r},${r * .55} 0 0 1 ${r * 1.5},0" style="animation-delay:${(fase(2.2) + i * .3).toFixed(2)}s"/>`).join("")}</g>`;
  }
  if (t === "pc") {
    const c = "#64748b", on = salud !== "apagado";
    return cajaC(cx, cy, 24, 18, 4, c) + cajaC(cx + 2, cy - 3, 6, 4, 10, c) +
      caja([cx - 18, cy - 4], 40, 5, 30, c, `<g transform="{der}"><rect x="3" y="3" width="34" height="24" rx="1" fill="${tono(c, -.75)}"/><rect x="5" y="5" width="30" height="20" fill="${on ? "#38bdf8" : "#1e293b"}" opacity=".45"/></g>`);
  }
  if (t === "movil")
    return caja([cx - 6, cy + 4], 16, 4, 30, col, `<g transform="{der}"><rect x="1.5" y="2" width="13" height="26" rx="1.5" fill="${salud === "apagado" ? "#334155" : "#fbcfe8"}" opacity=".6"/></g>`);
  if (t === "iot")
    return cajaC(cx, cy, 22, 22, 12, col, `<g transform="{der}">${led(16, 6)}</g>`);
  return cajaC(cx, cy, 30, 30, 20, "#64748b", `<g transform="{der}">${led(24, 8)}</g>`);
}

// polilínea en el plano → path isométrico con esquinas redondeadas; largo y punto medio del tramo más largo
function trazo(pts) {
  const P = pts.map((p) => ISO(p[0], p[1], 2));
  let d = `M${pt(P[0])}`, largo = 0, mejor = { l: 0, p: P[0] };
  for (let i = 1; i < P.length; i++) {
    const A = P[i - 1], B = P[i], seg = Math.hypot(B[0] - A[0], B[1] - A[1]);
    if (seg < .5) continue;
    largo += seg;
    if (seg > mejor.l) mejor = { l: seg, p: [(A[0] + B[0]) / 2, (A[1] + B[1]) / 2] };
    const C = P[i + 1];
    if (!C) { d += ` L${pt(B)}`; break; }
    const s2 = Math.hypot(C[0] - B[0], C[1] - B[1]) || 1, r = Math.min(12, seg / 2, s2 / 2);
    const u1 = [(B[0] - A[0]) / seg, (B[1] - A[1]) / seg], u2 = [(C[0] - B[0]) / s2, (C[1] - B[1]) / s2];
    d += ` L${pt([B[0] - u1[0] * r, B[1] - u1[1] * r])} Q${pt(B)} ${pt([B[0] + u2[0] * r, B[1] + u2[1] * r])}`;
  }
  return { d, largo, medio: mejor.p };
}
const trafico = (n) => (n.reporte?.red || []).reduce((s, i) => s + (i.rx || 0) + (i.tx || 0), 0);

function pintarTopologia() {
  if (EN_TABLET) return;
  const nodos = ESTADO.nodos;
  const { pos, porId } = layout(nodos);
  const ahora = Date.now() / 1000;
  const fase = (dur) => -(ahora % dur).toFixed(2);   // desfase negativo: la animación sigue por donde iba
  const pl = (id) => [pos[id].x + W / 2, pos[id].y];   // punto del equipo en el plano
  let zonas = "", halos = "", cables = "", luces = "", etqC = "", equipos = "", etqs = "", i = 0;
  // velocidad negociada del puerto (Mbps → "1G"): clase de grosor y texto de la etiqueta
  const velTxt = (m) => (m >= 10000 ? "10G" : m >= 2500 ? "2.5G" : m >= 1000 ? "1G" : m >= 100 ? "100M" : m > 0 ? "10M" : "");
  const velCls = (m) => (m > 0 ? ` vel-${m >= 10000 ? 10000 : m >= 2500 ? 2500 : m >= 1000 ? 1000 : 100}` : "");
  const conVel = (et, m) => (et && velTxt(m) ? `${et} · ${velTxt(m)}` : et);
  const cable = (ruta, cls, n, et) => {
    const id = `c${i++}`, { d, largo, medio } = trazo(ruta);
    halos += `<path class="cab-halo ${cls}" d="${d}"/>`;
    cables += `<path id="${id}" class="cab ${cls}" d="${d}"/>`;
    if (et) {
      const w = et.length * 5.9 + 12;
      etqC += `<g class="etq-cab" transform="translate(${pt(medio)})"><rect x="${-w / 2}" y="-8" width="${w}" height="16" rx="8"/><text x="0" y="3.3" text-anchor="middle">${esc(et)}</text></g>`;
    }
    if (!cls.includes("activo")) return;
    // velocidad en 3 escalones según el tráfico del equipo (escalones: que no salte al repintar)
    const tr = n ? trafico(n) : 0, vel = tr > 2e6 ? 230 : tr > 5e4 ? 150 : 95;
    const dur = Math.max(1.4, largo / vel), f = fase(dur), tipo = cls.split(" ")[0];
    const luz = (r, cl, ini, inv) => `<circle r="${r}" class="${cl}"><animateMotion dur="${dur.toFixed(2)}s" begin="${ini.toFixed(2)}s" repeatCount="indefinite"${inv ? ' keyPoints="1;0" keyTimes="0;1" calcMode="linear"' : ""}><mpath href="#${id}"/></animateMotion></circle>`;
    luces += `<g class="luz ${tipo} ${cls.includes("vlan20") ? "vlan20" : ""}">${luz(7.5, "estela", f + .06)}${luz(4.2, "estela2", f + .03)}${luz(2.5, "", f)}${tr > 5e4 ? luz(2.1, "", f - dur / 2, true) : ""}</g>`;
  };
  // zonas en el suelo: cada hipervisor o punto WiFi con su grupo de equipos (solo la más externa)
  const hijos = {};
  for (const n of nodos) if (n.padre && porId[n.padre]) (hijos[n.padre] ||= []).push(n.id);
  const bajo = (id) => [id, ...(hijos[id] || []).flatMap(bajo)];
  const enZona = new Set();
  for (const n of nodos) {
    if (!pos[n.id] || enZona.has(n.id) || !["hipervisor", "wifi", "extensor"].includes(n.tipo) && n.id !== "ap-unifi") continue;
    const ids = bajo(n.id).filter((id) => pos[id]);
    if (ids.length < 3) continue;
    ids.forEach((id) => enZona.add(id));
    const xs = ids.map((id) => pl(id)[0]), ys = ids.map((id) => pl(id)[1]), m = 80;
    const [x0, x1, y0, y1] = [Math.min(...xs) - m, Math.max(...xs) + m, Math.min(...ys) - m - 20, Math.max(...ys) + m];
    const c = TIPO_COLOR[n.tipo] || TIPO_COLOR.desconocido, o = ISO(x0 + 14, y0 + 30);
    const k = (n.nombre.length > 26 ? n.nombre.slice(0, 25) + "…" : n.nombre);
    zonas += `<g class="zona-g" style="--c:${c}"><polygon class="zona-p" points="${[ISO(x0, y0), ISO(x1, y0), ISO(x1, y1), ISO(x0, y1)].map(pt).join(" ")}"/>
      <g transform="matrix(.606,.35,-.65,.375,${pt(o)})"><text class="zona-t" x="0" y="0">${esc(k)}</text><text class="zona-s" x="0" y="17">${ids.length - 1} equipos</text></g></g>`;
  }
  // cables del árbol: bus en escalera (codo a mitad de profundidad, los hermanos lo comparten)
  for (const n of nodos) {
    const p = porId[n.padre];
    if (!p || !pos[n.id] || !pos[p.id]) continue;
    const [ax, ay] = pl(p.id), [bx, by] = pl(n.id), b = pos[n.id];
    const caido = !n.online && !VIRT.has(n.tipo) && !n.sin_agente, apagado = n.salud === "apagado";
    const tipo = ["vm", "lxc"].includes(n.tipo) ? "virtual" : n.punteado || n.tipo === "wifi" ? "inalambrico" : "fisico";
    const cls = [tipo, apagado ? "apagado" : caido ? "caido" : (n.online || VIRT.has(n.tipo) || n.vm?.estado === "running") && "activo"].filter(Boolean).join(" ");
    const ruta = b.tronco != null   // rejilla: baja por la troncal de la columna y entra de lado
      ? [[ax, ay], [ax, (ay + b.y0) / 2], [b.tronco, (ay + b.y0) / 2], [b.tronco, by], [bx, by]]
      : [[ax, ay], [ax, (ay + by) / 2], [bx, (ay + by) / 2], [bx, by]];
    cable(ruta, cls + velCls(n.enlace_vel), n, conVel(n.enlace, n.enlace_vel));
  }
  // enlaces extra (túnel WireGuard, 2º cable…): codo a mitad de X; varios entre el mismo par, separados
  const repes = {};
  ESTADO.enlaces.forEach((e) => {
    if (!pos[e.a] || !pos[e.b]) return;
    const par = [e.a, e.b].sort().join("|"), k = repes[par] = (repes[par] ?? -1) + 1;
    const [ax, ay] = pl(e.a), [bx, by] = pl(e.b), off = k * 16, mx = (ax + bx) / 2 + off;
    cable([[ax + off * .3, ay], [mx, ay], [mx, by], [bx + off * .3, by]], `${e.tipo || "inalambrico"} activo ${e.punteado ? "punteado" : ""} ${e.clase || ""}${velCls(e.velocidad_mbps)}`, null, conVel(e.etiqueta, e.velocidad_mbps));
  });
  // equipos del fondo hacia delante; etiquetas encima de todo
  for (const n of [...nodos].filter((n) => pos[n.id]).sort((a, b) => ISO(...pl(a.id))[1] - ISO(...pl(b.id))[1])) {
    const [cx, cy] = ISO(...pl(n.id)), m = metricas(n), salud = VIRT.has(n.tipo) ? "ok" : n.salud, col = TIPO_COLOR[n.tipo] || TIPO_COLOR.desconocido;
    equipos += `<g class="nodo disp ${salud}" data-id="${esc(n.id)}">
      <title>${esc(n.nombre)}${m ? ` — CPU ${m.cpu?.toFixed(0)}% · RAM ${m.ram?.toFixed(0)}%` : ""}</title>
      <ellipse class="halo" cx="${cx.toFixed(1)}" cy="${cy.toFixed(1)}" rx="44" ry="22" fill="url(#halo)" style="color:${col}"/>
      <ellipse class="alarma" cx="${cx.toFixed(1)}" cy="${cy.toFixed(1)}" rx="40" ry="20" style="animation-delay:${fase(1.4)}s"/>
      <g class="cuerpo">${dispositivo(n, cx, cy, salud, fase)}</g></g>`;
    const nombre = n.nombre.length > 20 ? n.nombre.slice(0, 19) + "…" : n.nombre, sub = subtitulo(n);
    const con = m && n.online !== false, w = Math.max(nombre.length * 6.6, sub.length * 5.8, 100) + 26, h = con ? 37 : 31;
    const ty = cy - (ALTO[n.tipo] || 40) - 14 - h / 2;
    const barra = (x, v) => v == null ? "" : `<rect x="${x}" y="17" width="${w / 2 - 17}" height="3" rx="1.5" class="pista"/><rect x="${x}" y="17" width="${((w / 2 - 17) * Math.min(v, 100)) / 100}" height="3" rx="1.5" fill="${COLOR[nivelUso(v) || "ok"]}"/>`;
    etqs += `<g class="nodo etq ${salud}" data-id="${esc(n.id)}" transform="translate(${cx.toFixed(1)},${ty.toFixed(1)})" style="--c:${col}">
      <rect class="caja" x="${-w / 2}" y="-15" width="${w}" height="${h}" rx="7"/><rect class="barra-c" x="${-w / 2}" y="-15" width="4" height="${h}" rx="2"/>
      <circle cx="${w / 2 - 9}" cy="-6" r="3.2" fill="${COLOR[salud] || COLOR.apagado}"/>
      <text class="nom" x="${-w / 2 + 11}" y="-2">${esc(nombre)}</text><text class="ip" x="${-w / 2 + 11}" y="10">${esc(sub)}</text>
      ${con ? barra(-w / 2 + 11, m.cpu) + barra(3, m.ram) : ""}</g>`;
  }
  const temp = document.createElementNS("http://www.w3.org/2000/svg", "svg");   // medir el dibujo para encajar la vista
  temp.style.cssText = "position:absolute;visibility:hidden";
  temp.innerHTML = `<g>${zonas}${equipos}${etqs}</g>`;
  document.body.appendChild(temp);
  const bb = temp.firstChild.getBBox();
  temp.remove();
  BASE = { x: bb.x - 30, y: bb.y - 30, w: bb.width + 60, h: bb.height + 60 };
  const v = VISTA || BASE;
  $("#topologia").innerHTML = `<svg viewBox="${v.x} ${v.y} ${v.w} ${v.h}" class="red3d">
    <defs><radialGradient id="halo"><stop offset="0" stop-color="currentColor" stop-opacity=".5"/><stop offset=".6" stop-color="currentColor" stop-opacity=".14"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></radialGradient>
      <pattern id="puntos" width="22" height="22" patternUnits="userSpaceOnUse"><circle cx="1.2" cy="1.2" r="1.2" fill="#c9d1dc"/></pattern>
      <filter id="brillo" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="2.4" result="b"/><feMerge><feMergeNode in="b"/><feMergeNode in="SourceGraphic"/></feMerge></filter></defs>
    <rect x="${BASE.x - 4000}" y="${BASE.y - 4000}" width="${BASE.w + 8000}" height="${BASE.h + 8000}" class="fondo-iso"/>
    <rect x="${BASE.x - 4000}" y="${BASE.y - 4000}" width="${BASE.w + 8000}" height="${BASE.h + 8000}" fill="url(#puntos)"/>
    ${zonas}<g class="halos">${halos}</g><g class="cables">${cables}</g><g filter="url(#brillo)">${luces}</g>${etqC}${equipos}${etqs}</svg>`;
  const raiz = $("#topologia");
  raiz.querySelectorAll(".nodo").forEach((g) => g.addEventListener("click", () => {
    if (!arrastrado) abrir(g.dataset.id, raiz.querySelector(`.etq[data-id="${CSS.escape(g.dataset.id)}"] rect.caja`));
  }));
}

// zoom (rueda o botones) y desplazamiento (arrastrar); se conserva entre refrescos
let BASE = null, VISTA = null, arrastrado = false;
function aplicarVista() {
  const svg = $("#topologia svg");
  if (svg && VISTA) svg.setAttribute("viewBox", `${VISTA.x} ${VISTA.y} ${VISTA.w} ${VISTA.h}`);
  $("#zoom-nivel").textContent = VISTA ? Math.round((100 * BASE.w) / VISTA.w) + "%" : "100%";
}
// f > 1 acerca; (px, py) es el punto fijo en coordenadas del dibujo (por defecto el centro)
function zoom(f, px, py) {
  const v = VISTA || BASE;
  px ??= v.x + v.w / 2; py ??= v.y + v.h / 2;
  const w = Math.min(BASE.w * 1.5, Math.max(BASE.w / 8, v.w / f)), k = w / v.w;
  VISTA = { x: px - (px - v.x) * k, y: py - (py - v.y) * k, w, h: v.h * k };
  aplicarVista();
}
function aDibujo(svg, cx, cy) {
  const p = new DOMPoint(cx, cy).matrixTransform(svg.getScreenCTM().inverse());
  return [p.x, p.y];
}
function iniciarZoom() {
  const cont = $("#topologia");
  cont.addEventListener("wheel", (e) => {
    if (!BASE) return;
    e.preventDefault();
    zoom(e.deltaY < 0 ? 1.15 : 1 / 1.15, ...aDibujo(cont.querySelector("svg"), e.clientX, e.clientY));
  }, { passive: false });
  let ini = null;
  cont.addEventListener("pointerdown", (e) => {
    if (!BASE || e.button !== 0) return;
    ini = { x: e.clientX, y: e.clientY, v: { ...(VISTA || BASE) } };
    arrastrado = false;
  });
  window.addEventListener("pointermove", (e) => {
    if (!ini) return;
    const dx = e.clientX - ini.x, dy = e.clientY - ini.y;
    if (!arrastrado && Math.hypot(dx, dy) < 4) return;
    arrastrado = true;
    cont.classList.add("moviendo");
    const m = cont.querySelector("svg").getScreenCTM(), esc = 1 / m.a;  // unidades del dibujo por píxel
    VISTA = { ...ini.v, x: ini.v.x - dx * esc, y: ini.v.y - dy * esc };
    aplicarVista();
  });
  window.addEventListener("pointerup", () => {
    ini = null;
    cont.classList.remove("moviendo");
    setTimeout(() => (arrastrado = false), 0);  // el click que sigue al arrastre no abre el nodo
  });
  $("#zoom-mas").addEventListener("click", () => zoom(1.3));
  $("#zoom-menos").addEventListener("click", () => zoom(1 / 1.3));
  $("#zoom-ajustar").addEventListener("click", () => { VISTA = null; pintarTopologia(); aplicarVista(); });
}

// ---------- cabecera, alertas, tarjetas ----------
function pintarResumen() {
  const r = ESTADO.resumen;
  const chips = [
    `<span class="chip"><span class="punto" style="background:var(--ok)"></span><b data-n="r:ok" data-v="${r.ok}">${r.ok}</b>/${r.total} sanos</span>`,
    r.critico && `<span class="chip"><span class="punto" style="background:var(--critico)"></span><b data-n="r:critico" data-v="${r.critico}">${r.critico}</b> críticas</span>`,
    r.aviso && `<span class="chip"><span class="punto" style="background:var(--aviso)"></span><b data-n="r:aviso" data-v="${r.aviso}">${r.aviso}</b> avisos</span>`,
    r.info && `<span class="chip"><span class="punto" style="background:var(--info)"></span><b>${r.info}</b> info</span>`,
  ];
  $("#resumen").innerHTML = chips.filter(Boolean).join("");
  animarNumeros($("#resumen"));
  $("#actualizado").textContent = "Actualizado " + new Date(ESTADO.ts * 1000).toLocaleTimeString("es-ES");
  document.title = (r.critico ? `(${r.critico}) ` : "") + "Infraestructura";
}

// agrupa las alertas por equipo: una entrada por equipo con todas sus alertas y el peor nivel
function agruparAlertas(nodos, incluirInfo = true) {
  const orden = { critico: 0, aviso: 1, info: 2 };
  return nodos.map((n) => ({ nodo: n, alertas: n.alertas.filter((a) => incluirInfo || a.nivel !== "info")
      .sort((x, y) => orden[x.nivel] - orden[y.nivel]) }))
    .filter((g) => g.alertas.length)
    .map((g) => ({ ...g, nivel: g.alertas[0].nivel }))
    .sort((x, y) => orden[x.nivel] - orden[y.nivel] || x.nodo.nombre.localeCompare(y.nodo.nombre));
}

function pintarAlertas() {
  const orden = { critico: 0, aviso: 1, info: 2 };
  const lista = ESTADO.nodos.flatMap((n) => n.alertas.map((a) => ({ ...a, nodo: n })))
    .sort((a, b) => orden[a.nivel] - orden[b.nivel] || a.nodo.nombre.localeCompare(b.nodo.nombre));
  $("#n-alertas").textContent = lista.length ? `· ${lista.length}` : "";
  $("#alertas").innerHTML = lista.length
    ? lista.map((a) => `<li class="${a.nivel}" data-id="${esc(a.nodo.id)}"><span class="punto" style="background:${COLOR[a.nivel]};margin-top:6px"></span><span class="quien">${esc(a.nodo.nombre)}</span><span class="que">${esc(a.texto)}</span></li>`).join("")
    : '<li class="vacio">Todo en orden</li>';
  $("#alertas").querySelectorAll("li[data-id]").forEach((li) => li.addEventListener("click", () => abrir(li.dataset.id, li)));
}

const FILTROS = { todos: "Todos", problemas: "Con problemas", hipervisor: "Hipervisores", vm: "VMs y LXC", red: "Red", pc: "Equipos", iot: "IoT y otros", docker: "Docker" };
function pasaFiltro(n) {
  if (filtro === "todos") return true;
  if (filtro === "docker") return false;
  if (filtro === "problemas") return n.salud === "critico" || n.salud === "aviso";
  if (filtro === "red") return ["router", "switch", "extensor"].includes(n.tipo);
  if (filtro === "iot") return ["iot", "movil", "desconocido"].includes(n.tipo);
  if (filtro === "pc") return ["pc", "externo", "servidor"].includes(n.tipo);
  if (filtro === "vm") return ["vm", "lxc"].includes(n.tipo);
  return n.tipo === filtro;
}

function barra(nombre, v, k) {
  if (v == null) return "";
  const n = k ? ` data-n="${esc(k)}" data-v="${v.toFixed(1)}"` : "";
  return `<div class="barra"><span>${nombre}</span><div class="pista"><div class="relleno ${nivelUso(v)}"${n && n + ' data-w="1"'} style="width:${Math.min(v, 100)}%"></div></div><span class="val"${n} data-s="%">${v.toFixed(0)}%</span></div>`;
}

// ---------- animación (GSAP) ----------
// números y barras con data-n (clave estable) y data-v (valor): al redibujar se anima desde el valor anterior
const ANTERIOR = new Map();
const conGsap = () => window.gsap && !matchMedia("(prefers-reduced-motion: reduce)").matches;
function animarNumeros(raiz) {
  raiz.querySelectorAll("[data-n]").forEach((el) => {
    const k = el.dataset.n + (el.dataset.w ? ":w" : ""), v = +el.dataset.v;
    const prev = ANTERIOR.has(k) ? ANTERIOR.get(k) : el.dataset.arco || el.dataset.n.startsWith("mt:") ? 0 : null;
    ANTERIOR.set(k, v);
    if (prev == null || prev === v || !conGsap()) return;
    if (el.dataset.w) return gsap.fromTo(el, { width: Math.min(prev, 100) + "%" }, { width: Math.min(v, 100) + "%", duration: .9, ease: "power2.out" });
    if (el.dataset.arco) return gsap.fromTo(el, { strokeDashoffset: ARCO * (1 - prev / 100) }, { strokeDashoffset: ARCO * (1 - v / 100), duration: 1, ease: "power2.out" });
    const o = { v: prev }, suf = el.dataset.s || "";
    gsap.to(o, { v, duration: .9, ease: "power2.out", onUpdate: () => (el.textContent = Math.round(o.v) + suf) });
  });
}
// la tarjeta pulsada se estira hasta ocupar el panel de detalle
function morphDetalle(desde) {
  const det = $("#detalle");
  if (!desde || !conGsap()) return;
  det.classList.add("desde-tarjeta");  // sin la animación CSS, para medir su sitio final
  const r = desde.getBoundingClientRect(), d = det.getBoundingClientRect();
  const f = document.createElement("div");
  f.className = "fantasma-detalle";
  document.body.appendChild(f);
  gsap.timeline({ onComplete: () => f.remove() })
    .set(det, { opacity: 0 })
    .fromTo(f, { left: r.left, top: r.top, width: r.width, height: r.height, borderRadius: 16 },
      { left: d.left, top: d.top, width: d.width, height: d.height, borderRadius: 0, duration: .5, ease: "power3.inOut" })
    .to(det, { opacity: 1, duration: .2 }, "-=.1")
    .to(f, { opacity: 0, duration: .2 }, "<");
}

function insignias(n) {
  const r = n.reporte, out = [];
  if (n.ping) out.push(n.ping.ok ? `<span class="ins">${n.ping.unifi ? "en el AP UniFi" : `ping ${n.ping.ms?.toFixed(1)} ms`}</span>` : n.apagable ? '<span class="ins">apagado</span>' : '<span class="ins critico">sin ping</span>');
  if (r && n.online) {
    out.push(`<span class="ins">⏱ ${duracion(r.uptime)}</span>`);
    const ign = n.ignorar_servicios || [];
    const caidos = r.servicios.filter((s) => s.activo === "failed" && !ign.includes(s.unidad)).length;
    const activos = r.servicios.filter((s) => s.estado === "running").length;
    out.push(`<span class="ins ${caidos ? "critico" : "ok"}">${activos} servicios${caidos ? ` · ${caidos} caídos` : ""}</span>`);
    if (r.docker?.length) {
      const on = r.docker.filter((c) => c.estado === "running").length;
      out.push(`<span class="ins ${on < r.docker.length ? "aviso" : "ok"}">${on}/${r.docker.length} contenedores</span>`);
    }
    if (r.proxmox) {
      const on = r.proxmox.vms.filter((v) => v.estado === "running").length;
      out.push(`<span class="ins ok">${on}/${r.proxmox.vms.length} VMs</span>`);
    }
    const a = r.actualizaciones;
    if (a.pendientes != null) out.push(`<span class="ins ${a.seguridad ? "aviso" : a.pendientes ? "info" : "ok"}">${a.pendientes ? `${a.pendientes} actualiz.${a.seguridad ? ` (${a.seguridad} seg.)` : ""}` : "al día"}</span>`);
    if (a.reinicio) out.push('<span class="ins info">reinicio pendiente</span>');
    const t = Math.max(0, ...r.temperaturas.map((x) => x.c));
    if (t) out.push(`<span class="ins ${t > 85 ? "critico" : t > 75 ? "aviso" : ""}">${t.toFixed(0)} °C</span>`);
  }
  if (n.sin_agente) out.push(`<span class="ins">⏱ ${duracion(n.vm.uptime)}</span>`);
  if (n.snmp && !n.snmp.error && n.snmp.puertos) {
    const up = n.snmp.puertos.filter((p) => p.up).length;
    out.push(`<span class="ins ok">${up}/${n.snmp.puertos.length} puertos</span>`, `<span class="ins">⏱ ${duracion(n.snmp.uptime)}</span>`);
  }
  const il = n.ilo_datos;
  if (il && !il.error) {
    const fOk = il.fuentes.filter((f) => f.salud === "OK" && f.estado === "Enabled").length;
    const vMax = Math.max(0, ...il.ventiladores.map((v) => v.pct || 0));
    out.push(`<span class="ins ${il.encendido === "On" ? "ok" : ""}">${il.encendido === "On" ? "encendido" : "apagado"}</span>`,
      `<span class="ins">⚡ ${il.watts} W</span>`,
      `<span class="ins ${fOk < il.fuentes.length ? "critico" : "ok"}">${fOk}/${il.fuentes.length} fuentes</span>`,
      `<span class="ins">ventiladores ${vMax}%</span>`);
    if (il.entrada != null) out.push(`<span class="ins">entrada ${il.entrada} °C</span>`);
  }
  return out.join("");
}

function gpuEquipo(n) {
  const g = (n.reporte?.gpus || n.gpus || [])[0];
  if (!g) return "";
  const puntos = PANORAMA?.hosts?.[n.id] || [];
  const reciente = !!n.reporte?.recibido && Date.now() / 1000 - n.reporte.recibido <= 95;
  const porcentaje = (v) => Number.isFinite(v) ? `${v.toFixed(0)}%` : "sin lectura";
  const grafica = (k) => puntos.some((p) => Number.isFinite(p[k])) ? sparkline(puntos.map((p) => p[k]), { max: 100, color: k === "gpu" ? "var(--acento)" : "var(--ok)" }) : '<span class="ayuda">Aún no hay historial</span>';
  const vram = Number.isFinite(g.vram_usada) && g.vram_total > 0 ? 100 * g.vram_usada / g.vram_total : null;
  return `<div class="equipo-gpu"><div class="gpu-nombre">${esc(g.nombre)}</div>${reciente ? "" : '<div class="gpu-estado aviso">Última lectura · sin datos recientes</div>'}
    <div class="equipo-gpu-graficas"><div><div class="gpu-etiqueta"><span>GPU</span><b>${porcentaje(g.util)}</b></div>${grafica("gpu")}</div>
    <div><div class="gpu-etiqueta"><span>VRAM</span><b>${porcentaje(vram)}</b></div>${grafica("vram")}</div></div>
    <div class="gpu-pie">${Number.isFinite(g.temp) ? `${g.temp.toFixed(0)} °C` : "Temperatura sin lectura"} · ${Number.isFinite(g.watts) ? `${g.watts.toFixed(1)} W` : "Consumo sin lectura"} · histórico ${RANGOS_DASH.find(([h]) => h === horasDash)?.[1] || ""}</div></div>`;
}

function pintarTarjetas() {
  $("#filtros").innerHTML = Object.entries(FILTROS).map(([k, v]) => `<button data-f="${k}" class="${k === filtro ? "activo" : ""}">${v}</button>`).join("");
  $("#filtros").querySelectorAll("button").forEach((b) => b.addEventListener("click", () => cambiarFiltro(b.dataset.f)));
  const nodos = ESTADO.nodos.filter((n) => !VIRT.has(n.tipo) && pasaFiltro(n));
  $("#tarjetas").innerHTML = nodos.map((n) => {
    const m = metricas(n);
    const r = n.reporte;
    const sub = [subtitulo(n), r?.so || n.so || n.fabricante || n.modelo].filter(Boolean).join(" · ");
    const alertas = n.alertas.filter((a) => a.nivel !== "info").slice(0, 3)
      .map((a) => `<div class="${a.nivel}">• ${esc(a.texto)}</div>`).join("");
    return `<div class="tarjeta ${n.salud}" data-id="${esc(n.id)}">
      <div class="t-cab">${icono(n.tipo)}
        <div style="min-width:0"><div class="t-nombre">${esc(n.nombre)}</div><div class="t-sub">${esc(sub)}</div></div>
        <span class="estado"><span class="punto" style="background:${COLOR[n.salud]}"></span>${NOMBRE_SALUD[n.salud]}</span>
      </div>
      ${m && n.online ? `<div class="barras">${barra("CPU", m.cpu, n.id + ":cpu")}${barra("RAM", m.ram, n.id + ":ram")}${barra("Disco", m.disco, n.id + ":disco")}</div>` : ""}
      ${gpuEquipo(n)}
      <div class="insignias">${insignias(n)}</div>
      ${alertas ? `<div class="t-alertas">${alertas}</div>` : ""}
    </div>`;
  }).join("");
  $("#tarjetas").querySelectorAll(".tarjeta").forEach((t) => t.addEventListener("click", () => abrir(t.dataset.id, t)));
  animarNumeros($("#tarjetas"));
  pintarDockers();
}

// cambio de filtro animado: las tarjetas que siguen se desplazan a su sitio nuevo,
// las que salen se desvanecen encogiendo (copias fantasma) y las nuevas aparecen creciendo
let animandoHasta = 0;
function cambiarFiltro(f) {
  if (f === filtro) return;
  const zona = $("#v-equipos");
  const clave = (el) => el.dataset.id || (el.dataset.dk ? "dk:" + el.dataset.dk : "cab:" + el.textContent.slice(0, 40));
  const piezas = () => zona.querySelectorAll("#tarjetas .tarjeta, #dockers .tarjeta, #dockers .cab-equipos");
  const base = zona.getBoundingClientRect();
  const antes = new Map();
  piezas().forEach((el) => antes.set(clave(el), { r: el.getBoundingClientRect(), el }));
  filtro = f;
  pintarTarjetas();
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  animandoHasta = Date.now() + 900;  // que el refresco de 5 s no corte la animación
  const curva = "cubic-bezier(.2, .8, .2, 1)";
  let i = 0;
  piezas().forEach((el) => {
    const k = clave(el), viejo = antes.get(k);
    if (viejo) {
      antes.delete(k);
      const r = el.getBoundingClientRect(), dx = viejo.r.left - r.left, dy = viejo.r.top - r.top;
      if (dx || dy) el.animate([{ transform: `translate(${dx}px, ${dy}px)` }, { transform: "none" }], { duration: 500, easing: curva });
    } else {
      el.animate([{ opacity: 0, transform: "scale(.9) translateY(8px)" }, { opacity: 1, transform: "none" }],
        { duration: 420, delay: 160 + Math.min(i++, 10) * 30, easing: curva, fill: "backwards" });
    }
  });
  zona.style.position = "relative";
  for (const { r, el } of antes.values()) {
    const fantasma = el.cloneNode(true);
    Object.assign(fantasma.style, { position: "absolute", margin: 0, pointerEvents: "none", zIndex: 1,
      left: r.left - base.left + "px", top: r.top - base.top + "px", width: r.width + "px", height: r.height + "px" });
    zona.appendChild(fantasma);
    fantasma.animate([{ opacity: 1, transform: "none" }, { opacity: 0, transform: "scale(.88)" }], { duration: 260, easing: "ease-in", fill: "forwards" })
      .finished.then(() => fantasma.remove());
  }
}

// contenedores de esta máquina como tarjetas, igual que un equipo más
const HOSTS_DOCKER = ["work"];
// contenedores con network_mode host: Docker no publica puertos, se ponen a mano
const PUERTOS_RED_HOST = { homeassistant: ["8123"] };
function saludDocker(c) {
  if (c.estado === "running") return c.detalle.includes("unhealthy") ? "aviso" : "ok";
  if (c.estado === "exited" || c.estado === "created") return "apagado";
  return "critico";  // restarting, dead, paused…
}
function pintarDockers() {
  const grupos = (modulo("docker_host") ? HOSTS_DOCKER : []).map((id) => ESTADO.nodos.find((n) => n.id === id)).filter((n) => n?.reporte?.docker?.length);
  const visibles = (c) => filtro === "todos" || filtro === "docker" || (filtro === "problemas" && ["aviso", "critico"].includes(saludDocker(c)));
  $("#dockers").innerHTML = grupos.map((n) => {
    const lista = n.reporte.docker.filter(visibles).sort((a, b) => a.nombre.localeCompare(b.nombre));
    if (!lista.length) return "";
    const on = n.reporte.docker.filter((c) => c.estado === "running").length;
    const viejo = !n.online ? '<span class="ins aviso">datos del último reporte</span>' : "";
    return `<div class="cab-equipos"><h2>Docker · ${esc(n.nombre)}</h2><span class="ayuda">${on}/${n.reporte.docker.length} en marcha</span>${viejo}</div>
      <div class="dk-grid">${lista.map((c) => {
        const sal = saludDocker(c);
        const lista_p = c.puertos.length ? c.puertos : PUERTOS_RED_HOST[c.nombre] || [];
        const puertos = lista_p.length ? `puerto ${lista_p.join(", ")}` : "sin puerto publicado";
        return `<div class="tarjeta ${sal}" data-host="${esc(n.id)}" data-dk="${esc(c.nombre)}">
          <div class="t-cab">${icono("docker")}
            <div style="min-width:0"><div class="t-nombre">${esc(c.nombre)}</div><div class="t-sub">${esc(puertos)}</div></div>
            <span class="estado"><span class="punto" style="background:${COLOR[sal]}"></span>${sal === "ok" ? "En marcha" : sal === "apagado" ? "Parado" : NOMBRE_SALUD[sal]}</span>
          </div>
        </div>`;
      }).join("")}</div>`;
  }).join("");
  $("#dockers").querySelectorAll(".tarjeta").forEach((t) => t.addEventListener("click", () => { abrir(t.dataset.host, t); pestana = "docker"; pintarDetalle(false); }));
}

// ---------- detalle ----------
function abrir(id, desde) {
  if (window.gsap) { gsap.killTweensOf(["#detalle", "#velo"]); gsap.set(["#detalle", "#velo"], { clearProps: "all" }); }
  const yaAbierto = !$("#detalle").hidden;
  if (seleccionado !== id) pestana = "resumen";
  seleccionado = id;
  $("#detalle").hidden = $("#velo").hidden = false;
  pintarDetalle(true);
  if (!yaAbierto) morphDetalle(desde);
}
function cerrar() {
  if (!seleccionado) return;
  seleccionado = null;
  const det = $("#detalle"), velo = $("#velo");
  const fin = () => {
    if (seleccionado) return;  // se volvió a abrir mientras se cerraba
    det.hidden = velo.hidden = true;
    det.classList.remove("desde-tarjeta");
    window.gsap?.set([det, velo], { clearProps: "all" });
  };
  if (!conGsap()) return fin();
  gsap.timeline({ onComplete: fin })
    .to(det, { x: 60, opacity: 0, duration: .25, ease: "power2.in" })
    .to(velo, { opacity: 0, duration: .25 }, "<");
}

function pestanas(n) {
  const r = n.reporte, t = [["resumen", "Resumen"]];
  if (n.alertas.length) t.push(["alertas", "Alertas", n.alertas.length]);
  if (r) {
    t.push(["servicios", "Servicios", r.servicios.length]);
    if (r.docker) t.push(["docker", "Docker", r.docker.length]);
    if (r.proxmox) t.push(["vms", "VMs", r.proxmox.vms.length]);
    t.push(["almacenamiento", "Discos"], ["red", "Red"], ["actualizaciones", "Actualizaciones", r.actualizaciones.pendientes || ""]);
    if (ESTADO.wazuh?.vulns) t.push(["software", "Software"]);
  }
  if (n.tipo === "switch" || n.tipo === "router") t.push(["puertos", "Puertos", n.snmp?.puertos?.length || ""]);
  if ((n.ilo_datos && !n.ilo_datos.error) || n.smart?.discos?.length) t.push(["hardware", "Hardware"]);
  return t;
}

const dato = (k, v) => `<div class="dato"><div class="k">${k}</div><div class="v">${v}</div></div>`;

function vistaResumen(n) {
  const r = n.reporte, d = [];
  if (r) {
    d.push(dato("Sistema", esc(r.so)), dato("Kernel", esc(r.kernel)), dato("CPU", `${esc(r.cpu_modelo || "")}<br><span class="mono">${r.nucleos} núcleos · carga ${r.carga.join(" / ")}</span>`),
      dato("Encendido", duracion(r.uptime)), dato("RAM", `${bytes(r.memoria.usada)} / ${bytes(r.memoria.total)}`),
      dato("Swap", r.memoria.swap_total ? `${bytes(r.memoria.swap_usada)} / ${bytes(r.memoria.swap_total)}` : "sin swap"),
      dato("IPs", r.ips.map((i) => `<span class="mono">${esc(i.ip)} <span style="color:var(--tenue)">${esc(i.iface)}</span></span>`).join("<br>")),
      dato("Virtualización", esc(r.virtual === "none" ? "física" : r.virtual)), dato("Último dato", hace(r.recibido)));
    if (r.gpus?.length) d.push(dato("GPU", r.gpus.map((g) => `${esc(g.nombre)} · ${g.util}% · VRAM ${g.vram_usada}/${g.vram_total} MiB · ${g.temp} °C · ${g.watts} W`).join("<br>")));
    if (r.proxmox) d.push(dato("Proxmox", esc(r.proxmox.version.split("(")[0])));
    if (r.temperaturas.length) d.push(dato("Temperaturas", r.temperaturas.map((t) => `${esc(t.sensor)} <b>${t.c} °C</b>`).join("<br>")));
  } else if (n.sin_agente) {
    const v = n.vm;
    d.push(dato("VM", `${v.vmid} · ${v.tipo}`), dato("Estado", esc(v.estado)), dato("CPU", `${v.cpu}% de ${v.vcpus} vCPU`),
      dato("RAM", `${bytes(v.mem)} / ${bytes(v.mem_total)}`), dato("Disco asignado", bytes(v.disco_total)), dato("Encendida", duracion(v.uptime)));
  } else if (n.snmp && !n.snmp.error) {
    const s = n.snmp;
    d.push(dato("Modelo", esc(n.modelo || "")), dato("Nombre", esc(s.nombre)), dato("Encendido", duracion(s.uptime)),
      dato("CPU (5 min)", s.cpu != null ? s.cpu + "%" : "–"), dato("Memoria", s.mem != null ? s.mem.toFixed(0) + "%" : "–"),
      dato("PoE", s.poe.total ? `${s.poe.uso} W / ${s.poe.total} W` : "–"), dato("Temperatura", s.temps.length ? Math.max(...s.temps) + " °C" : "–"),
      dato("Software", `<span class="mono" style="font-size:11.5px">${esc(s.descr.split("\n")[0])}</span>`));
  }
  const il = n.ilo_datos;
  if (il && !il.error) {
    if (!r) d.push(dato("Modelo", `${esc(il.modelo)}<br><span class="mono">serie ${esc(il.serie)}</span>`),
      dato("CPU", `${il.cpus} × ${esc(il.cpu)}`), dato("RAM", `${il.ram_gb} GB`));
    d.push(dato("Estado", `${il.encendido === "On" ? "encendido" : "apagado"} · salud ${esc(il.salud)}`), dato("Consumo", `${il.watts} W`),
      dato("BIOS", esc(il.bios)), dato("iLO", `${esc(il.firmware)} · ${esc(il.licencia || "")}<br><a href="https://${esc(n.ilo)}" target="_blank" rel="noopener">abrir iLO</a>`));
  }
  if (n.descripcion) d.push(dato("Descripción", esc(n.descripcion)));
  if (n.red) d.push(dato("Red", `<span class="mono">${esc(n.red)}</span>`));
  if (n.so && !r) d.push(dato("Sistema", esc(n.so)));
  if (n.ip) d.push(dato("IP", `<span class="mono">${esc(n.ip)}${n.ip_extra ? `<br>${esc(n.ip_extra)}` : ""}</span>`));
  if (n.ssh) d.push(dato("Acceso", `<code>${esc(n.ssh)}</code>${n.via ? ` <span style="color:var(--tenue)">${esc(n.via)}</span>` : ""}`));
  if (n.web) d.push(dato("Web", `<a href="${esc(n.web)}" target="_blank" rel="noopener">${esc(n.web)}</a>`));
  if (n.fabricante) d.push(dato("Fabricante", esc(n.fabricante)));
  if (n.mac) d.push(dato("MAC", `<span class="mono">${esc(n.mac)}</span>`));
  if (n.padre) d.push(dato("Conectado a", esc((ESTADO.nodos.find((x) => x.id === n.padre) || {}).nombre || n.padre) + (n.enlace ? ` · ${esc(n.enlace)}` : "")));
  if (n.ping) d.push(dato("Ping", n.ping.ok ? (n.ping.unifi ? "conectado al AP UniFi (no contesta al ping)" : `${n.ping.ms.toFixed(1)} ms`) : '<span style="color:var(--critico)">sin respuesta</span>'));
  let html = `<div class="rejilla-info">${d.join("")}</div>`;
  if (n.agente && !r) html += notaAgente(n);
  if ((n.tipo === "switch" || n.tipo === "router") && (!n.snmp || n.snmp.error)) html += notaSnmp(n);
  if (!n.sin_agente && !VIRT.has(n.tipo)) {
    html += `<div class="barra-herr"><h2>Historial</h2><div class="rango">${[[1, "1 h"], [6, "6 h"], [24, "24 h"], [168, "7 días"], [720, "30 días"]]
      .map(([h, t]) => `<button data-h="${h}" class="${h === horas ? "activo" : ""}">${t}</button>`).join("")}</div></div><div class="graficas" id="graficas"></div>`;
  }
  return html;
}

function notaAgente(n) {
  return `<div class="nota">Este equipo aún no tiene el agente instalado. Desde <b>work</b>:
<pre>~/infra-panel/alta.sh ${esc(n.id)}</pre></div>`;
}
function notaSnmp(n) {
  return `<div class="nota"><b>SNMP sin configurar${n.snmp?.error ? ` (${esc(n.snmp.error)})` : ""}.</b> Activa SNMP de solo lectura en el equipo, limitado al panel:
<pre>configure terminal
 ip access-list standard PANEL-SNMP
  permit 192.168.1.172
 exit
 snmp-server community &lt;COMUNIDAD&gt; RO PANEL-SNMP
end
write memory</pre>
y pon la comunidad en <code>~/infra-panel/datos/topologia.json</code> (campo <code>"snmp"</code> del nodo).</div>`;
}

function tabla(cols, filas, clsFila = () => "") {
  return `<table><thead><tr>${cols.map((c) => `<th${c.num ? ' style="text-align:right"' : ""}>${c.t}</th>`).join("")}</tr></thead><tbody>${filas.map((f) =>
    `<tr class="${clsFila(f)}">${cols.map((c) => `<td class="${c.num ? "num" : ""}">${c.f(f)}</td>`).join("")}</tr>`).join("")}</tbody></table>`;
}

function buscador(clave, ph) {
  return `<input class="buscar" data-busca="${clave}" placeholder="${ph}" value="${esc(busquedas[clave] || "")}">`;
}
const coincide = (clave, ...txt) => !busquedas[clave] || txt.join(" ").toLowerCase().includes(busquedas[clave].toLowerCase());

function vistaServicios(r) {
  const orden = (s) => (s.activo === "failed" ? 0 : s.estado === "running" ? 1 : 2);
  const lista = r.servicios.filter((s) => coincide("srv", s.unidad, s.descripcion)).sort((a, b) => orden(a) - orden(b) || a.unidad.localeCompare(b.unidad));
  const caidos = r.servicios.filter((s) => s.activo === "failed").length;
  return `<div class="barra-herr">${buscador("srv", "Buscar servicio…")}<span class="ins ok">${r.servicios.filter((s) => s.estado === "running").length} en ejecución</span>${caidos ? `<span class="ins critico">${caidos} caídos</span>` : ""}</div>` +
    tabla([
      { t: "", f: (s) => `<span class="punto" style="background:${s.activo === "failed" ? COLOR.critico : s.estado === "running" ? COLOR.ok : COLOR.apagado}"></span>` },
      { t: "Servicio", f: (s) => `<span class="mono">${esc(s.unidad)}</span>` },
      { t: "Estado", f: (s) => esc(`${s.activo} · ${s.estado}`) },
      { t: "Descripción", f: (s) => `<span style="color:var(--suave)">${esc(s.descripcion)}</span>` },
    ], lista, (s) => (s.activo === "failed" ? "fallo" : ""));
}

function vistaDocker(r) {
  const lista = r.docker.filter((c) => coincide("dk", c.nombre, c.imagen, c.proyecto)).sort((a, b) => a.proyecto.localeCompare(b.proyecto) || a.nombre.localeCompare(b.nombre));
  return `<div class="barra-herr">${buscador("dk", "Buscar contenedor…")}</div>` + tabla([
    { t: "", f: (c) => `<span class="punto" style="background:${c.estado === "running" ? (c.detalle.includes("unhealthy") ? COLOR.aviso : COLOR.ok) : c.estado === "exited" ? COLOR.apagado : COLOR.critico}"></span>` },
    { t: "Contenedor", f: (c) => `<b>${esc(c.nombre)}</b>${c.proyecto ? `<br><span style="color:var(--tenue);font-size:12px">${esc(c.proyecto)}</span>` : ""}` },
    { t: "Imagen", f: (c) => `<span class="mono">${esc(c.imagen)}</span>` },
    { t: "Estado", f: (c) => esc(c.detalle) },
    { t: "Puertos", f: (c) => `<span class="mono">${esc(c.puertos.join(", "))}</span>` },
  ], lista);
}

function vistaVMs(r) {
  return tabla([
    { t: "", f: (v) => `<span class="punto" style="background:${v.estado === "running" ? COLOR.ok : COLOR.apagado}"></span>` },
    { t: "ID", f: (v) => v.vmid },
    { t: "Nombre", f: (v) => `<b>${esc(v.nombre)}</b> <span style="color:var(--tenue)">${v.tipo}</span>` },
    { t: "CPU", num: 1, f: (v) => `${v.cpu}% · ${v.vcpus} vCPU` },
    { t: "RAM", num: 1, f: (v) => `${bytes(v.mem)} / ${bytes(v.mem_total)}` },
    { t: "Disco", num: 1, f: (v) => bytes(v.disco_total) },
    { t: "Encendida", num: 1, f: (v) => (v.estado === "running" ? duracion(v.uptime) : esc(v.estado)) },
    { t: "Arranque auto", f: (v) => (v.arranque ? "sí" : '<span style="color:var(--aviso)">no</span>') },
  ], r.proxmox.vms.sort((a, b) => a.vmid - b.vmid));
}

function vistaDiscos(r) {
  let html = tabla([
    { t: "Montaje", f: (d) => `<span class="mono">${esc(d.punto)}</span>` },
    { t: "Dispositivo", f: (d) => `<span class="mono" style="color:var(--suave)">${esc(d.dispositivo)} · ${esc(d.tipo)}</span>` },
    { t: "Uso", f: (d) => barra("", pct(d.usado, d.total)) },
    { t: "Usado / total", num: 1, f: (d) => `${bytes(d.usado)} / ${bytes(d.total)}` },
  ], r.discos);
  if (r.proxmox?.almacenamiento?.length) {
    html += "<h2>Almacenamiento Proxmox</h2>" + tabla([
      { t: "Nombre", f: (s) => `<b>${esc(s.nombre)}</b> <span style="color:var(--tenue)">${esc(s.tipo)}</span>` },
      { t: "Estado", f: (s) => esc(s.estado) },
      { t: "Uso", f: (s) => (s.total ? barra("", pct(s.usado, s.total)) : "–") },
      { t: "Usado / total", num: 1, f: (s) => `${bytes(s.usado)} / ${bytes(s.total)}` },
    ], r.proxmox.almacenamiento);
  }
  return html;
}

function vistaRed(r) {
  return tabla([
    { t: "", f: (i) => `<span class="punto" style="background:${i.estado === "up" ? COLOR.ok : COLOR.apagado}"></span>` },
    { t: "Interfaz", f: (i) => `<span class="mono">${esc(i.nombre)}</span>` },
    { t: "MAC", f: (i) => `<span class="mono" style="color:var(--suave)">${esc(i.mac)}</span>` },
    { t: "Enlace", num: 1, f: (i) => (i.velocidad > 0 ? `${i.velocidad >= 1000 ? i.velocidad / 1000 + " Gb" : i.velocidad + " Mb"}` : esc(i.estado)) },
    { t: "↓ Recibe", num: 1, f: (i) => bits(i.rx) },
    { t: "↑ Envía", num: 1, f: (i) => bits(i.tx) },
  ], r.red);
}

// ---------- Wazuh por equipo: vulnerabilidades e inventario (ideas de Action1) ----------
// gravedad de Wazuh → [clase de color, texto, peso para ordenar]; «-» = CVE aún sin puntuar
const SEV = { Critical: ["critico", "Crítica", 4], High: ["serio", "Alta", 3], Medium: ["aviso", "Media", 2], Low: ["info", "Baja", 1], "-": ["", "Sin puntuar", 0] };
const sevIns = (s) => `<span class="ins ${(SEV[s] || SEV["-"])[0]}">${(SEV[s] || SEV["-"])[1]}</span>`;
const wzEquipo = {}; // id → {t, d}: d undefined = cargando, null = error; el servidor lo renueva cada hora
function wazuhEquipo(id) {
  const c = wzEquipo[id];
  if (!c || Date.now() - c.t > 600000) {
    wzEquipo[id] = { t: Date.now(), d: c?.d };
    api(`api/wazuh_equipo?id=${encodeURIComponent(id)}`)
      .then((d) => { wzEquipo[id].d = d.equipo || {}; wzEquipo[id].recibido = d.recibido; })
      .catch(() => { wzEquipo[id].d = null; })
      .finally(() => { if (seleccionado === id && (pestana === "actualizaciones" || pestana === "software")) pintarDetalle(false); });
  }
  return wzEquipo[id];
}
// ¿qué paquetes pendientes corrigen una vulnerabilidad? (cruce por nombre con lo que reporta el agente)
function parchesConRiesgo(pendientes, vulns) {
  const v = Object.fromEntries((vulns || []).map((f) => [f[0], f]));
  return pendientes.map((p) => ({ p, v: v[p] })).sort((a, b) => (b.v?.[4] ?? -1) - (a.v?.[4] ?? -1) || a.p.localeCompare(b.p));
}

function vistaActualizaciones(r, n) {
  const a = r.actualizaciones, w = modulo("wazuh") ? wazuhEquipo(n.id) : {}, cuenta = ESTADO.wazuh?.vulns?.[n.id];
  if (a.pendientes == null) return '<div class="nota">Calculando actualizaciones… (tarda un par de minutos tras arrancar el agente)</div>';
  const pend = parchesConRiesgo(a.paquetes, w.d?.vulns), conCve = pend.filter((x) => x.v).length;
  const enPend = new Set(a.paquetes);
  let html = `<div class="rejilla-info">${dato("Pendientes", a.pendientes)}${a.seguridad != null ? dato("De seguridad", a.seguridad) : ""}${dato("Corrigen CVE", w.d ? conCve : "…")}${dato("Reinicio pendiente", a.reinicio ? "sí" : "no")}${dato("Revisado", hace(a.revisado))}</div>`;
  html += a.paquetes.length ? `<div class="sp-log-tit">Pendientes, primero los que corrigen vulnerabilidades</div>` + tabla([
    { t: "Paquete", f: (x) => `<span class="mono">${esc(x.p)}</span>` },
    { t: "Corrige", f: (x) => (x.v ? `${sevIns(x.v[3])} <span class="mono">${esc(x.v[2])}</span>${x.v[5] > 1 ? ` <small>+${x.v[5] - 1}</small>` : ""}` : '<span style="color:var(--tenue)">—</span>') },
    { t: "Puntuación", num: 1, f: (x) => (x.v?.[4] != null ? x.v[4].toFixed(1) : "") },
  ], pend, (x) => (x.v && SEV[x.v[3]]?.[2] >= 3 ? "fallo" : "")) : '<div class="nota">El sistema está al día.</div>';
  if (!modulo("wazuh")) return html;
  html += `<div class="sp-log-tit" style="margin-top:14px">Vulnerabilidades según Wazuh</div>`;
  if (!cuenta && w.d && !w.d.vulns) return html + '<div class="nota">Wazuh no detecta paquetes vulnerables en este equipo (o no lo analiza).</div>';
  if (cuenta) html += `<div class="insignias">${Object.keys(SEV).filter((k) => cuenta[k]).map((k) => `<span class="ins ${SEV[k][0]}">${cuenta[k]} ${SEV[k][1].toLowerCase()}</span>`).join("")}</div>`;
  if (w.d === undefined) return html + '<div class="nota">Cargando detalle de Wazuh…</div>';
  if (w.d === null) return html + '<div class="nota">No se pudo leer el detalle de Wazuh.</div>';
  return html + tabla([
    { t: "Paquete", f: (f) => `<span class="mono">${esc(f[0])}</span> <small style="color:var(--tenue)">${esc(f[1])}</small>` },
    { t: "Peor CVE", f: (f) => `<a class="mono" style="white-space:nowrap" href="https://nvd.nist.gov/vuln/detail/${encodeURIComponent(f[2])}" target="_blank" rel="noopener">${esc(f[2])}</a>${f[5] > 1 ? ` <small>+${f[5] - 1}</small>` : ""}` },
    { t: "Gravedad", f: (f) => sevIns(f[3]) },
    { t: "Puntuación", num: 1, f: (f) => (f[4] != null ? f[4].toFixed(1) : "") },
    { t: "Parche", f: (f) => (enPend.has(f[0]) ? '<span class="ins ok">disponible</span>' : '<span style="color:var(--tenue)">aún no</span>') },
  ], w.d.vulns || []) + `<div class="ayuda" style="margin-top:6px">Los ${(w.d.vulns || []).length} paquetes con peor puntuación · Wazuh lo recalcula cada hora${w.recibido ? ` · recibido ${hace(w.recibido)}` : ""}</div>`;
}

function vistaSoftware(n) {
  const w = wazuhEquipo(n.id);
  if (w.d === undefined) return '<div class="nota">Cargando inventario de Wazuh…</div>';
  if (!w.d?.paquetes?.length) return '<div class="nota">Wazuh no tiene inventario de software de este equipo.</div>';
  const lista = w.d.paquetes.filter((p) => coincide("sw", p[0], p[1]));
  return `<div class="barra-herr">${buscador("sw", "Buscar paquete…")}<span class="ins">${w.d.paquetes.length} instalados</span></div>` +
    tabla([{ t: "Paquete", f: (p) => `<span class="mono">${esc(p[0])}</span>` }, { t: "Versión", f: (p) => `<span class="mono">${esc(p[1])}</span>` }], lista.slice(0, 500)) +
    (lista.length > 500 ? `<div class="ayuda">Mostrando 500 de ${lista.length}: afina la búsqueda</div>` : "");
}

function vistaPuertos(n) {
  const s = n.snmp;
  if (!s || s.error || !s.puertos) return notaSnmp(n);
  const fisicos = s.puertos.filter((p) => !p.nombre.startsWith("Po") && !p.nombre.startsWith("Ap"));
  let html = `<div class="puertos">${fisicos.map((p) => `<div class="puerto ${p.up ? "up" : ""} ${p.admin ? "" : "off"}" title="${esc(p.alias)}">${esc(p.nombre.replace(/^[A-Za-z]+/, ""))}<small>${p.up ? (p.velocidad >= 1000 ? p.velocidad / 1000 + "G" : p.velocidad + "M") : p.admin ? "–" : "off"}</small></div>`).join("")}</div>`;
  html += tabla([
    { t: "", f: (p) => `<span class="punto" style="background:${p.up ? COLOR.ok : p.admin ? COLOR.apagado : COLOR.critico}"></span>` },
    { t: "Puerto", f: (p) => `<span class="mono">${esc(p.nombre)}</span>` },
    { t: "Descripción", f: (p) => esc(p.alias) },
    { t: "Velocidad", num: 1, f: (p) => (p.up ? `${p.velocidad} Mb` : "–") },
    { t: "↓", num: 1, f: (p) => bits(p.rx) },
    { t: "↑", num: 1, f: (p) => bits(p.tx) },
    { t: "Errores", num: 1, f: (p) => p.errores },
  ], fisicos.filter((p) => p.up));
  if (s.vecinos?.length) html += "<h2>Vecinos CDP</h2>" + tabla([
    { t: "Puerto local", f: (v) => `<span class="mono">${esc(v.puerto)}</span>` },
    { t: "Equipo", f: (v) => esc(v.equipo) },
    { t: "Puerto remoto", f: (v) => `<span class="mono">${esc(v.puerto_remoto)}</span>` },
  ], s.vecinos);
  return html;
}

const SMART_ESTADO = { 0: "Correcto", 1: "Falla SMART", 2: "Falla (Scrutiny)", 3: "Falla SMART y Scrutiny" };

function vistaSmart(sc) {
  const temp = (d) => (d.temp == null ? "–" : `<b title="${d.temp_min == null ? "" : `Mín–máx: ${d.temp_min}–${d.temp_max} °C`}" style="color:${d.temp >= 70 ? COLOR.critico : d.temp >= 60 ? COLOR.aviso : "inherit"}">${d.temp} °C</b>`);
  return '<h2>Discos (SMART · Scrutiny)</h2>' + tabla([
    { t: "", f: (d) => `<span class="punto" style="background:${d.estado ? COLOR.critico : COLOR.ok}"></span>` },
    { t: "Disco", f: (d) => `<span class="mono">${esc(d.tipo || d.nombre)}</span>` },
    { t: "Modelo", f: (d) => esc(d.modelo) },
    { t: "Capacidad", num: 1, f: (d) => (d.capacidad ? `${Math.round(d.capacidad / 1e9)} GB` : "–") },
    { t: "Estado", f: (d) => esc(SMART_ESTADO[d.estado] ?? "Falla") },
    { t: "Temp.", num: 1, f: (d) => temp(d) },
    { t: "Uso", num: 1, f: (d) => (d.horas == null ? "–" : `${Math.round(d.horas).toLocaleString("es-ES")} h`) },
  ], sc.discos) + `<div class="nota">Última lectura ${sc.discos[0]?.lectura ? hace(Math.max(...sc.discos.map((d) => d.lectura || 0))) : "–"} · Scrutiny lee los discos cada hora. Web: <a href="${esc(perfil.scrutiny)}" target="_blank" rel="noopener">${esc(perfil.scrutiny.replace(/^https?:../, ""))}</a></div>`;
}

function vistaHardware(n) {
  const il = n.ilo_datos, smart = n.smart?.discos?.length ? vistaSmart(n.smart) : "";
  if (!il || il.error) return smart;
  const pto = (s) => `<span class="punto" style="background:${s === "OK" ? COLOR.ok : COLOR.critico}"></span>`;
  return smart + "<h2>Fuentes de poder</h2>" + tabla([
    { t: "", f: (f) => pto(f.estado === "Enabled" ? f.salud : "") },
    { t: "Fuente", f: (f) => esc(f.nombre) },
    { t: "Capacidad", num: 1, f: (f) => `${f.watts} W` },
    { t: "Estado", f: (f) => `${esc(f.salud)} · ${esc(f.estado)}` },
  ], il.fuentes) + "<h2>Ventiladores</h2>" + tabla([
    { t: "", f: (v) => pto(v.salud) },
    { t: "Ventilador", f: (v) => esc(v.nombre) },
    { t: "Velocidad", num: 1, f: (v) => `${v.pct}%` },
  ], il.ventiladores) + "<h2>Temperaturas</h2>" + tabla([
    { t: "", f: (t) => pto(t.salud) },
    { t: "Sensor", f: (t) => esc(t.sensor.replace(/^\d+-/, "")) },
    { t: "Actual", num: 1, f: (t) => `<b>${t.c} °C</b>` },
    { t: "Límite", num: 1, f: (t) => (t.critico ? `${t.critico} °C` : "–") },
  ], il.temps);
}

function vistaAlertas(n) {
  return n.alertas.length ? tabla([
    { t: "", f: (a) => `<span class="punto" style="background:${COLOR[a.nivel]}"></span>` },
    { t: "Nivel", f: (a) => a.nivel },
    { t: "Alerta", f: (a) => esc(a.texto) },
  ], n.alertas) : '<div class="nota">Sin alertas.</div>';
}

function pintarDetalle(recargarGraficas) {
  const n = ESTADO.nodos.find((x) => x.id === seleccionado);
  if (!n) return cerrar();
  if (recargarGraficas) animarEntrada($("#det-cuerpo"));
  const r = n.reporte;
  $("#det-nombre").innerHTML = `<span class="punto" style="background:${COLOR[n.salud]};margin-right:8px;vertical-align:middle"></span>${esc(n.nombre)}`;
  $("#det-sub").textContent = [n.ip, r?.so, n.modelo, n.tipo].filter(Boolean).join(" · ");
  const ts = pestanas(n);
  if (!ts.some(([k]) => k === pestana)) pestana = "resumen";
  $("#det-tabs").innerHTML = ts.map(([k, t, c]) => `<button data-t="${k}" class="${k === pestana ? "activo" : ""}">${t}${c ? `<span class="cuenta">${c}</span>` : ""}</button>`).join("");
  $("#det-tabs").querySelectorAll("button").forEach((b) => b.addEventListener("click", () => { pestana = b.dataset.t; pintarDetalle(true); }));
  const foco = document.activeElement?.dataset?.busca;
  const vistas = {
    resumen: () => vistaResumen(n), alertas: () => vistaAlertas(n), servicios: () => vistaServicios(r), docker: () => vistaDocker(r),
    vms: () => vistaVMs(r), almacenamiento: () => vistaDiscos(r), red: () => vistaRed(r), actualizaciones: () => vistaActualizaciones(r, n), software: () => vistaSoftware(n),
    puertos: () => vistaPuertos(n), hardware: () => vistaHardware(n),
  };
  const cuerpo = $("#det-cuerpo");
  const graficasPrevias = pestana === "resumen" && !recargarGraficas ? $("#graficas") : null;
  cuerpo.innerHTML = vistas[pestana]();
  if (graficasPrevias && $("#graficas")) $("#graficas").replaceWith(graficasPrevias);
  cuerpo.querySelectorAll("[data-busca]").forEach((inp) => {
    inp.addEventListener("input", () => { busquedas[inp.dataset.busca] = inp.value; pintarDetalle(false); });
    if (inp.dataset.busca === foco) { inp.focus(); inp.setSelectionRange(inp.value.length, inp.value.length); }
  });
  cuerpo.querySelectorAll(".rango button").forEach((b) => b.addEventListener("click", () => { horas = +b.dataset.h; pintarDetalle(true); }));
  if (pestana === "resumen" && recargarGraficas && $("#graficas")) cargarGraficas(n);
}

// ---------- gráficas ----------
async function cargarGraficas(n) {
  const datos = await api(`api/historia?host=${encodeURIComponent(n.id)}&horas=${horas}`);
  const cont = $("#graficas");
  if (!cont) return;
  const series = [];
  const hay = (k) => datos.some((d) => d[k] != null);
  if (hay("cpu")) series.push({ t: "CPU", k: ["cpu"], max: 100, fmt: (v) => v.toFixed(0) + "%" });
  if (hay("gpu")) series.push({ t: "GPU %", k: ["gpu"], max: 100, fmt: (v) => v.toFixed(0) + "%" });
  if (hay("vram")) series.push({ t: "VRAM %", k: ["vram"], max: 100, fmt: (v) => v.toFixed(0) + "%" });
  if (hay("gpu_temp")) series.push({ t: "Temp GPU", k: ["gpu_temp"], fmt: (v) => v.toFixed(0) + " °C" });
  if (hay("gpu_w")) series.push({ t: "Potencia GPU", k: ["gpu_w"], fmt: (v) => v.toFixed(0) + " W" });
  if (hay("mem")) series.push({ t: "RAM", k: ["mem"], max: 100, fmt: (v) => v.toFixed(0) + "%" });
  if (hay("disco")) series.push({ t: "Disco /", k: ["disco"], max: 100, fmt: (v) => v.toFixed(1) + "%" });
  if (hay("rx")) series.push({ t: "Red ↓ recibe · ↑ envía", k: ["rx", "tx"], fmt: bits });
  if (hay("watts")) series.push({ t: "Consumo", k: ["watts"], fmt: (v) => v.toFixed(0) + " W" });
  if (hay("temp")) series.push({ t: "Temperatura de entrada", k: ["temp"], fmt: (v) => v.toFixed(0) + " °C" });
  if (hay("ping")) series.push({ t: "Latencia ping", k: ["ping"], fmt: (v) => v.toFixed(1) + " ms" });
  if (!series.length) { cont.innerHTML = '<div class="nota">Aún no hay historial.</div>'; return; }
  cont.innerHTML = series.map((s, i) => `<div class="grafica"><div class="tit"><span>${s.t}</span><b id="g-v${i}"></b></div><canvas id="g${i}"></canvas></div>`).join("");
  series.forEach((s, i) => dibujar($(`#g${i}`), datos, s, $(`#g-v${i}`)));
}

function dibujar(canvas, datos, s, etiqueta) {
  const dpr = window.devicePixelRatio || 1;
  const w = canvas.clientWidth, h = canvas.clientHeight;
  canvas.width = w * dpr; canvas.height = h * dpr;
  const c = canvas.getContext("2d");
  c.scale(dpr, dpr);
  const pts = datos.filter((d) => s.k.some((k) => d[k] != null));
  if (pts.length < 2) return;
  const t0 = pts[0].t, t1 = pts[pts.length - 1].t;
  const vals = pts.flatMap((d) => s.k.map((k) => d[k] ?? 0));
  const max = s.max ?? (Math.max(...vals) * 1.15 || 1);
  const X = (t) => 4 + ((w - 8) * (t - t0)) / Math.max(1, t1 - t0);
  const Y = (v) => h - 16 - ((h - 22) * Math.min(v, max)) / max;
  c.strokeStyle = "#1c2531"; c.lineWidth = 1;
  [0.25, 0.5, 0.75, 1].forEach((f) => { c.beginPath(); c.moveTo(0, Y(max * f)); c.lineTo(w, Y(max * f)); c.stroke(); });
  const colores = ["#38bdf8", "#a78bfa"];
  s.k.forEach((k, i) => {
    const serie = pts.filter((d) => d[k] != null);
    c.beginPath();
    serie.forEach((d, j) => (j ? c.lineTo(X(d.t), Y(d[k])) : c.moveTo(X(d.t), Y(d[k]))));
    c.strokeStyle = colores[i]; c.lineWidth = 1.6; c.stroke();
    if (s.k.length === 1) {
      c.lineTo(X(serie[serie.length - 1].t), h - 16); c.lineTo(X(serie[0].t), h - 16); c.closePath();
      const g = c.createLinearGradient(0, 0, 0, h); g.addColorStop(0, "rgba(56,189,248,.25)"); g.addColorStop(1, "rgba(56,189,248,0)");
      c.fillStyle = g; c.fill();
    }
  });
  c.fillStyle = "#566273"; c.font = "10px system-ui";
  const f = (t) => new Date(t * 1000).toLocaleString("es-ES", horas > 24 ? { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" } : { hour: "2-digit", minute: "2-digit" });
  c.fillText(f(t0), 4, h - 3);
  const fin = f(t1); c.fillText(fin, w - c.measureText(fin).width - 4, h - 3);
  const ult = pts[pts.length - 1], picos = s.k.map((k) => Math.max(...pts.map((d) => d[k] ?? 0)));
  etiqueta.textContent = s.k.map((k) => s.fmt(ult[k] ?? 0)).join(" · ") + `  (máx ${picos.map(s.fmt).join(" · ")})`;
}

// ---------- accesos: tabla de máquinas con su SSH ----------
function copiar(texto, boton) {
  // el panel va por http en la LAN: navigator.clipboard no existe fuera de https
  const t = document.createElement("textarea");
  t.value = texto; document.body.appendChild(t); t.select();
  try { document.execCommand("copy"); boton.textContent = "✓"; } catch { boton.textContent = "✗"; }
  t.remove();
  setTimeout(() => (boton.textContent = "Copiar"), 1200);
}
// Comandos del portátil Proxmox, ejecutados desde work.
const COMANDOS_HOST = [
  ["Proxmox (portátil)", [
    ["~/infra-panel/proxmox.sh proxmox2 estado", "Encendido o apagado (por ping)"],
    ["~/infra-panel/proxmox.sh proxmox2 apagar --si", "Apagado ordenado de sus invitados actuales y del host"],
    ["~/infra-panel/proxmox.sh proxmox2 encender", "Encender por Wake-on-LAN desde work"],
  ]],
];
// Comandos del laboratorio LPI (VMs 200-205 en el DL380, red aislada vmbr1/vmbr2), ejecutados desde work.
const COMANDOS_LAB = [
  ["Laboratorio LPI", [
    ["~/lab-lpi/lab.sh estado", "Ver qué VMs están encendidas"],
    ["~/lab-lpi/lab.sh encender lpic1", "Encender solo las de LPIC-1 (deb/rpm/suse)"],
    ["~/lab-lpi/lab.sh encender lpic2", "Encender el router lpic2-srv y sus 2 clientes"],
    ["~/lab-lpi/lab.sh encender", "Encender las 6"],
    ["~/lab-lpi/lab.sh apagar", "Apagar las 6 (apagado ordenado)"],
    ["~/lab-lpi/lab.sh limpiar", "Volver todas al snapshot 'limpio' (borra lo hecho en clase)"],
    ["~/lab-lpi/lab.sh snapshot", "Apagar, rehacer el snapshot 'limpio' con el estado actual y volver a encender"],
  ]],
  ["Laboratorio Windows / Active Directory (red LAB-2901)", [
    ["winsrv", "Escritorio remoto (RDP) a Windows Server 2025, 10.20.0.10, usuario labadmin"],
    ["win11", "Escritorio remoto (RDP) a Windows 11 Pro, 10.20.0.20, usuario labadmin"],
    ["lab-win estado", "Ver qué VMs Windows están encendidas y sus snapshots"],
    ["lab-win encender", "Encender las 2 (o: lab-win encender winsrv / win11)"],
    ["lab-win apagar", "Apagar las 2 (apagado ordenado)"],
    ["lab-win limpiar", "Volver al snapshot 'limpio' y encender (borra lo hecho en clase)"],
    ["lab-win snapshot", "Rehacer el snapshot 'limpio' con el estado actual (p. ej. con el rol AD ya instalado)"],
  ]],
  ["Cisco (3650 y 2901)", [
    ["ssh sw3650", "Switch 3650 por SSH (usuario admin; contraseña en ~/.cisco-2901, sin clave pública)"],
    ["ssh r2901", "Router 2901 por SSH (solo SSH, sin web)"],
    ["https://192.168.1.3", "Web del 3650 (usuario admin; certificado autofirmado, aceptar el aviso)"],
  ]],
];
function comandosHost() {
  if (!modulo("lab")) return "";
  return `<div class="comandos">${COMANDOS_HOST.map(([t, cmds]) => `<div class="bloque-cmd"><h3>${esc(t)}</h3>${cmds.map(([c, d]) =>
    `<div class="cmd"><code>${esc(c)}</code><button class="copiar" data-copiar="${esc(c)}">Copiar</button><span class="ayuda">${esc(d)}</span></div>`).join("")}</div>`).join("")}</div>`;
}
function comandosLab() {
  if (!modulo("lab")) return "";
  return `<div class="comandos">${COMANDOS_LAB.map(([t, cmds]) => `<div class="bloque-cmd"><h3>${esc(t)}</h3>${cmds.map(([c, d]) =>
    `<div class="cmd"><code>${esc(c)}</code><button class="copiar" data-copiar="${esc(c)}">Copiar</button><span class="ayuda">${esc(d)}</span></div>`).join("")}</div>`).join("")}</div>`;
}

function pintarAccesos() {
  const porId = Object.fromEntries(ESTADO.nodos.map((n) => [n.id, n]));
  const red = (n) => {
    const p = porId[n.padre];
    if (!p) return "";
    if (p.tipo === "vswitch") return `${p.nombre.split(" · ")[1]} · ${p.red}`;
    return p.nombre + (n.enlace ? ` · ${n.enlace}` : "");
  };
  const grupos = {};
  for (const n of ESTADO.nodos.filter((n) => n.ssh)) (grupos[n.grupo || "Infraestructura"] ||= []).push(n);
  $("#accesos").innerHTML = Object.entries(grupos).sort(([a], [b]) => (a === "Infraestructura" ? -1 : b === "Infraestructura" ? 1 : a.localeCompare(b)))
    .map(([g, lista]) => `<h2>${esc(g)}</h2>` + tabla([
      { t: "", f: (n) => `<span class="punto" style="background:${COLOR[n.salud]}" title="${NOMBRE_SALUD[n.salud]}"></span>` },
      { t: "Nombre", f: (n) => `<a href="#" data-abrir="${esc(n.id)}">${esc(n.nombre)}</a>` },
      { t: "Sistema", f: (n) => esc(n.reporte?.so || n.so || n.fabricante || "") },
      { t: "IP", f: (n) => `<span class="mono">${esc(n.ip || n.reporte?.ips?.[0]?.ip?.split("/")[0] || "")}${n.ip_extra ? ` · ${esc(n.ip_extra)}` : ""}</span>` },
      { t: "Red", f: (n) => esc(red(n)) },
      { t: "Acceso", f: (n) => `<code>${esc(n.ssh)}</code> <button class="copiar" data-copiar="${esc(n.ssh)}">Copiar</button>${n.via ? ` <span class="ayuda">${esc(n.via)}</span>` : ""}${n.web ? ` · <a href="${esc(n.web)}" target="_blank" rel="noopener">web</a>` : ""}` },
    ], lista.sort((a, b) => a.nombre.localeCompare(b.nombre))) + (g === "Infraestructura" ? comandosHost() : g === "Lab LPI" ? comandosLab() : "")).join("") +
    `<div class="nota">Los alias <code>ssh &lt;nombre&gt;</code> están en <code>~/.ssh/config</code> de <b>work</b>.</div>`;
  $("#accesos").querySelectorAll("[data-copiar]").forEach((b) => b.addEventListener("click", () => copiar(b.dataset.copiar, b)));
  $("#accesos").querySelectorAll("[data-abrir]").forEach((a) => a.addEventListener("click", (e) => { e.preventDefault(); abrir(a.dataset.abrir); }));
}

// ---------- vistas (pestañas) ----------
// ---------- Red: lo que se conecta al AP UniFi y su historial ----------
let RED = null, ultRed = 0;
const EVENTO_RED = { nuevo: ["Nuevo", "info"], conectado: ["Se conectó", "ok"], desconectado: ["Se fue", "apagado"], ip: ["Cambió de IP", "aviso"] };
const fechaHora = (t) => new Date(t * 1000).toLocaleString("es", { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
async function cargarRed(forzar) {
  if (!forzar && Date.now() - ultRed < 30000) return;
  ultRed = Date.now();
  try { RED = await api("api/red"); } catch { return; }
  pintarRed();
}
function pintarRed() {
  const cont = $("#red");
  if (!RED) { cont.innerHTML = '<div class="ayuda">Cargando…</div>'; return; }
  // un equipo del registro es un nodo conocido por su MAC o, si no, por su IP (Android cambia de MAC en cada WiFi; el Fire TV sale con la del extensor)
  const macs = Object.fromEntries(ESTADO.nodos.filter((n) => n.mac).map((n) => [n.mac.toLowerCase(), n]));
  const ips = Object.fromEntries(ESTADO.nodos.filter((n) => n.ip && n.tipo !== "extensor").map((n) => [n.ip, n]));
  const ipDe = Object.fromEntries(RED.dispositivos.map((d) => [d.mac, d.ip]));
  const porMac = new Proxy({}, { get: (_, mac) => macs[mac] || ips[ipDe[mac]] });
  const ds = [...RED.dispositivos].sort((a, b) => b.online - a.online || b.ultima - a.ultima);
  const enLinea = ds.filter((d) => d.online).length;
  const nombre = (d) => { const n = porMac[d.mac]; return n ? `<b>${esc(n.nombre)}</b>` : d.nombre ? esc(d.nombre) : '<span style="color:var(--tenue)">sin nombre</span>'; };
  cont.innerHTML = `
    <div class="red-cifras"><span class="chip"><b>${enLinea}</b> conectados ahora</span><span class="chip"><b>${ds.length}</b> vistos alguna vez</span>
      <span class="ayuda">Lo que ve el AP UniFi (U6 Enterprise). Lo de la WiFi del router no sale aquí. ${RED.ts ? "Leído " + hace(RED.ts) : ""}</span></div>
    <div class="red-cols">
      <div><h3>Equipos</h3>${tabla([
        { t: "", f: (d) => `<span class="punto-red ${d.online ? "ok" : "apagado"}" title="${d.online ? "conectado" : "desconectado"}"></span>` },
        { t: "Equipo", f: (d) => nombre(d) + (porMac[d.mac] && !porMac[d.mac].auto ? "" : ' <span class="ins">no está en la topología</span>') },
        { t: "IP", f: (d) => `<code>${esc(d.ip || "—")}</code>` },
        { t: "MAC", f: (d) => `<code>${esc(d.mac)}</code>` },
        { t: "Primera vez", f: (d) => fechaHora(d.primera) },
        { t: "Última vez", f: (d) => (d.online ? '<span style="color:var(--ok)">ahora</span>' : fechaHora(d.ultima)) },
      ], ds, (d) => (d.online ? "" : "apagado"))}</div>
      <div><h3>Historial</h3><ul class="red-eventos">${RED.eventos.map((e) => {
        const [txt, cls] = EVENTO_RED[e.tipo] || [e.tipo, "info"];
        return `<li><span class="ins ${cls}">${txt}</span><span class="ev-q">${porMac[e.mac] ? esc(porMac[e.mac].nombre) : esc(e.nombre || e.mac)}</span>
          <code>${esc(e.detalle)}</code><time>${fechaHora(e.ts)}</time></li>`;
      }).join("") || '<li class="ayuda">Todavía no ha pasado nada</li>'}</ul></div>
    </div>`;
}

// dentro de la tablet (el panel servido por /panel/ de la oficina) no hay Topología: con tantas animaciones pesa demasiado
let EN_TABLET = location.pathname.startsWith("/panel/");
if (EN_TABLET) document.documentElement.classList.add("en-tablet");
function vistaActual() {
  const v = location.hash.slice(1);
  if (v.startsWith("informe?") || v === "informe") return "informe";
  if (v === "ajustes" && perfil.rol === "admin") return v;
  if (v === "red" && !modulo("unifi")) return "inicio";
  if (EN_TABLET && v === "topologia") return "inicio";
  if (v === "seguridad") { if (modulo("seguridad")) location.replace("/seguridad/"); return "inicio"; } // enlace antiguo: ahora es una página propia
  return ["inicio", "topologia", "diagrama", "equipos", "red", "accesos", "alertas"].includes(v) ? v : v === "servicios" ? "equipos" : "inicio";
}
// anima la entrada de una zona solo al llegar a ella (no en cada refresco de 5 s)
function animarEntrada(el) {
  if (!el) return;
  el.classList.remove("entrando");
  void el.offsetWidth;
  el.classList.add("entrando");
  clearTimeout(el._entrando);
  el._entrando = setTimeout(() => el.classList.remove("entrando"), 1200);
}
let vistaPrevia = null;
function mostrarVista() {
  const v = vistaActual();
  if (v !== vistaPrevia) {
    vistaPrevia = v;
    animarEntrada($("#v-" + v));
    if (v === "ajustes") cargarAjustes();
    if (v === "informe") cargarInforme();
    $("#titulo-vista").textContent = $(`#vistas a[data-v="${v}"] .txt`).textContent;
    if (v === "inicio") { if (PANORAMA) requestAnimationFrame(pintarGraficasInicio); ultPanorama = 0; }
    if (v === "equipos" && Date.now() - ultPanorama > 60000) cargarPanorama();
    if (v === "red") cargarRed(true);
  }
  document.querySelectorAll(".vista").forEach((el) => (el.hidden = el.id !== "v-" + v));
  document.querySelectorAll("#vistas a").forEach((a) => a.classList.toggle("activo", a.dataset.v === v));
}
window.addEventListener("hashchange", mostrarVista);
iniciarZoom();

function pintarContadores() {
  const equipos = ESTADO.nodos.filter((n) => !VIRT.has(n.tipo));
  const mal = equipos.filter((n) => n.salud === "critico" || n.salud === "aviso").length;
  $("#n-equipos").textContent = equipos.length;
  const r = ESTADO.resumen, total = r.critico + r.aviso + r.info;
  const c = $("#n-alertas-nav");
  c.textContent = total || "";
  c.className = "cuenta " + (r.critico ? "critico" : r.aviso ? "aviso" : "");
  const caidos = (ESTADO.servicios || []).flatMap((g) => g.servicios).filter((s) => saludServicio(s)[0] === "critico").length;
  $("#n-servicios").textContent = caidos || "";
  $("#n-servicios").className = "cuenta " + (caidos ? "critico" : "");
  return mal;
}

// ---------- servicios ----------
function saludServicio(s) {
  const e = s.estado;
  if (!e) return ["apagado", s.comprobar || s.url ? "Comprobando…" : "Sin comprobación HTTP"];
  if (e.ok) return ["ok", "En marcha"];
  if (e.codigo) return ["aviso", `Error ${e.codigo}`];
  if (s.salud_host === "apagado") return ["apagado", "Equipo apagado"];
  return ["critico", "No responde"];
}
function pintarServicios() {
  const nombreHost = (id) => ESTADO.nodos.find((n) => n.id === id)?.nombre || id;
  $("#servicios").innerHTML = (ESTADO.servicios || []).map((g) => `
    <div class="cab-equipos sv-grupo"><h2>${esc(g.nombre)}</h2></div>
    <div class="sv-grid">${g.servicios.map((s) => {
      const [sal, texto] = saludServicio(s), e = s.estado;
      const detalle = e?.ok ? `${e.ms} ms` : e?.error ? esc(e.error) : "";
      const u = SVHIST?.uptime?.[s.id];
      return `<${s.url ? "a" : "div"} class="tarjeta servicio ${sal}"${s.url ? ` href="${esc(s.url)}" target="_blank" rel="noopener"` : ""}>
        <div class="t-cab">${icono(s.icono)}
          <div style="min-width:0"><div class="t-nombre">${esc(s.nombre)}</div><div class="t-sub">${esc(s.desc || "")}</div>${s.dns ? `<div class="sv-dns mono" title="Nombre interno (DNS del Pi-hole)">${esc(s.dns)}</div>` : ""}</div>
          <span class="estado"><span class="punto" style="background:${COLOR[sal]}"></span>${texto}</span>
        </div>
        <div class="sv-pie"><span class="ins">${esc(nombreHost(s.host))}</span>${detalle ? `<span class="ins">${detalle}</span>` : ""}${u?.h24 != null ? `<span class="ins" title="7 días: ${u.d7} %">24 h: ${u.h24.toFixed(u.h24 >= 99.95 ? 0 : 1)} %</span>` : ""}
          <span class="sv-url mono">${esc((s.url || "").replace(/^https?:\/\//, ""))}</span>${s.url ? '<span class="sv-abrir">Abrir ↗</span>' : ""}</div>
      </${s.url ? "a" : "div"}>`;
    }).join("")}</div>`).join("");
}

// ---------- inicio (dashboard) ----------
let horasDash = 24, PANORAMA = null, ultPanorama = 0;
const RANGOS_DASH = [[6, "6 h"], [24, "24 h"], [168, "7 días"], [720, "30 días"]];
// mapa de calor: rampa secuencial azul (oscuro = poco uso); tramos no lineales porque la CPU casi siempre va baja
const RAMPA = ["#104281", "#184f95", "#1c5cab", "#256abf", "#2a78d6", "#3987e5", "#5598e7", "#6da7ec", "#86b6ef", "#9ec5f4"];
const TRAMOS = [0, 2, 5, 10, 20, 30, 45, 60, 75, 90];
const colorCpu = (v) => RAMPA[TRAMOS.findLastIndex((x) => v >= x)];
const SERIE = ["#3987e5", "#d95926"];  // categórica: 1 azul, 2 naranja

const tip = document.createElement("div");
tip.id = "tip";
tip.hidden = true;
document.body.appendChild(tip);
function mostrarTip(e, html) {
  tip.innerHTML = html;
  tip.hidden = false;
  const w = tip.offsetWidth, h = tip.offsetHeight;
  tip.style.left = Math.min(e.clientX + 14, innerWidth - w - 8) + "px";
  tip.style.top = (e.clientY - h - 12 < 8 ? e.clientY + 16 : e.clientY - h - 12) + "px";
}
const ocultarTip = () => (tip.hidden = true);

function horaEje(t) {
  const d = new Date(t * 1000);
  return horasDash > 24 ? d.toLocaleDateString("es-ES", { day: "2-digit", month: "2-digit" }) : d.toLocaleTimeString("es-ES", { hour: "2-digit", minute: "2-digit" });
}
const horaTip = (t) => new Date(t * 1000).toLocaleString("es-ES", { weekday: "short", day: "2-digit", hour: "2-digit", minute: "2-digit" });
function maxBonito(v) {
  if (!(v > 0)) return 1;
  const p = 10 ** Math.floor(Math.log10(v)), f = v / p;
  return (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * p;
}
const marcasTiempo = (P, n = 5) => Array.from({ length: n }, (_, i) => P.desde + ((P.hasta - P.desde) * i) / (n - 1));

function kpi(id, etiqueta, valor, total, sub, nivel, ir, spark = "") {
  return `<a class="kpi ${nivel || ""}" href="#${ir}">
    <div class="k">${etiqueta}</div>
    <div class="v"><b data-n="kpi:${id}" data-v="${valor}">${valor}</b>${total != null ? `<small>/ ${total}</small>` : ""}</div>
    <div class="s">${sub}</div>${spark ? `<div class="kpi-spark">${spark}</div>` : ""}</a>`;
}
// serie del resumen guardado cada minuto (PANORAMA.resumen) para los sparklines de las cifras
const serieResumen = (f) => (PANORAMA?.resumen || []).map((r) => (r.total == null ? null : f(r)));

function pintarInicio() {
  const nodos = ESTADO.nodos.filter((n) => !VIRT.has(n.tipo));
  const reps = nodos.map((n) => n.reporte).filter(Boolean);
  const apagados = nodos.filter((n) => n.salud === "apagado").length;
  const online = nodos.filter((n) => n.online).length;
  const r = ESTADO.resumen;
  const servs = (ESTADO.servicios || []).flatMap((g) => g.servicios);
  const sOk = servs.filter((s) => saludServicio(s)[0] === "ok").length;
  const sFallo = servs.filter((s) => ["critico", "aviso"].includes(saludServicio(s)[0])).length;
  const sSinDatos = servs.length - sOk - sFallo;
  const nivel = r.critico || sFallo ? "critico" : r.aviso ? "aviso" : "ok";
  const estado = $("#dash-estado");
  estado.className = "dash-estado " + nivel;
  estado.innerHTML = `<span class="punto"></span><div><strong>${nivel === "critico" ? "Hay incidencias que revisar" : nivel === "aviso" ? "Hay avisos pendientes" : "Sin incidencias detectadas"}</strong><span>${r.critico} alertas críticas · ${r.aviso} avisos · ${sFallo} servicios con fallo${sSinDatos ? ` · ${sSinDatos} sin estado confirmado` : ""}</span></div><a href="#${r.critico || r.aviso ? "alertas" : "equipos"}">Revisar →</a>`;
  const vms = reps.flatMap((x) => x.proxmox?.vms || []);
  const dk = reps.flatMap((x) => x.docker || []);
  const act = reps.map((x) => x.actualizaciones).filter(Boolean);
  const pend = act.reduce((a, x) => a + (x.pendientes || 0), 0), seg = act.reduce((a, x) => a + (x.seguridad || 0), 0);
  const reinicio = act.filter((x) => x.reinicio).length;
  const aReiniciar = reps.filter((x) => x.actualizaciones?.reinicio).map((x) => x.nombre);
  const il = ESTADO.nodos.find((n) => n.ilo_datos)?.ilo_datos;
  $("#kpis").innerHTML = [
    kpi("eq", "Equipos", online, nodos.length, apagados ? `en línea · ${apagados} apagados a propósito` : "en línea", "", "equipos", sparkline(serieResumen((r) => r.online), { color: "var(--ok)" })),
    kpi("al", "Alertas", r.critico + r.aviso, null, r.critico ? `${r.critico} críticas · ${r.aviso} avisos` : r.aviso ? `${r.aviso} avisos` : "todo en orden",
      r.critico ? "critico" : r.aviso ? "aviso" : "ok", "alertas", sparkline(serieResumen((r) => r.critico + r.aviso), { color: "var(--critico)" })),
    kpi("sv", "Servicios", sOk, servs.length, sFallo ? `${sFallo} con fallo${sSinDatos ? ` · ${sSinDatos} sin confirmar` : ""}` : sSinDatos ? `${sSinDatos} sin estado confirmado` : servs.length ? "todos responden" : "sin servicios configurados",
      servs.some((s) => saludServicio(s)[0] === "critico") ? "critico" : "", "equipos", sparkline(serieResumen((r) => r.sv_ok), { color: "var(--acento)" })),
    kpi("vm", "VMs y LXC", vms.filter((v) => v.estado === "running").length, vms.length, "encendidas (Proxmox)", "", "equipos"),
    kpi("dk", "Contenedores", dk.filter((c) => c.estado === "running").length, dk.length, "Docker en marcha", "", "equipos"),
    kpi("up", "Actualizaciones", pend, null, [seg && `${seg} de seguridad`, reinicio && `reinicio: ${aReiniciar.join(", ")}`].filter(Boolean).join(" · ") || "pendientes en total",
      seg ? "aviso" : "", "equipos"),
  ].join("");
  $("#kpis").querySelectorAll(".kpi .v b").forEach((b) => b.insertAdjacentText("afterend", b.dataset.n === "kpi:w" && il?.encendido === "On" ? " W" : ""));
  animarNumeros($("#kpis"));

  // uso ahora: los más cargados primero
  const filas = nodos.map((n) => ({ n, m: metricas(n) })).filter((x) => x.m && x.n.online)
    .sort((a, b) => Math.max(b.m.cpu || 0, b.m.ram || 0, b.m.disco || 0) - Math.max(a.m.cpu || 0, a.m.ram || 0, a.m.disco || 0)).slice(0, 8);
  const celda = (v, k) => v == null ? '<span class="u-nada">—</span>' :
    `<div class="u-celda"><div class="pista"><div class="relleno ${nivelUso(v)}" data-n="${k}" data-v="${v.toFixed(1)}" data-w="1" style="width:${Math.min(v, 100)}%"></div></div><span class="val">${v.toFixed(0)}%</span></div>`;
  const tendencia = (id) => sparkline((PANORAMA?.hosts?.[id] || []).map((p) => p.cpu), { max: 100 }) || '<span class="u-nada">—</span>';
  $("#d-uso").innerHTML = `<div class="uso"><div class="u-cab"><span></span><span>CPU ${RANGOS_DASH.find(([h]) => h === horasDash)?.[1] || ""}</span><span>CPU</span><span>RAM</span><span>Disco</span></div>${filas.map(({ n, m }) =>
    `<div class="u-fila" data-id="${esc(n.id)}"><span class="u-nombre">${esc(n.nombre)}</span><span class="u-spark">${tendencia(n.id)}</span>${celda(m.cpu, "u:" + n.id + ":c")}${celda(m.ram, "u:" + n.id + ":r")}${celda(m.disco, "u:" + n.id + ":d")}</div>`).join("")}</div>`;
  $("#d-uso").querySelectorAll(".u-fila").forEach((f) => f.addEventListener("click", () => abrir(f.dataset.id, f)));
  animarNumeros($("#d-uso"));
  try { pintarCapacidad(); } catch (e) { console.error("capacidad:", e); }
  try { if (modulo("donde_cabe")) pintarDondeCabe(); } catch (e) { console.error("dónde cabe:", e); }
  try { pintarDiagnostico(); } catch (e) { console.error("diagnóstico:", e); }
  try { pintarRiesgo(); } catch (e) { console.error("riesgo:", e); }
  try { pintarEstadoServicios(); } catch (e) { console.error("servicios:", e); }
  try { pintarWazuh(); } catch (e) { console.error("wazuh:", e); }

  pintarGpusInicio();
  pintarRouterInicio();

  // switch
  const sw = ESTADO.nodos.find((n) => n.id === "cisco-3650")?.snmp;
  if (sw?.puertos) {
    const fis = sw.puertos.filter((p) => /^(Gi|Te|Fa)\d+\/\d+\/\d+$/.test(p.nombre));
    const up = fis.filter((p) => p.up).length;
    const mini = (k, v, s) => `<div class="mini"><div class="k">${k}</div><div class="v">${v}</div><div class="s">${s}</div></div>`;
    $("#d-cisco").innerHTML = `<div class="minis">${[
      mini("Puertos activos", `${up}<small>/ ${fis.length}</small>`, "con enlace"),
      mini("PoE", `${sw.poe?.uso ?? 0}<small> W</small>`, `de ${sw.poe?.total ?? "?"} W disponibles`),
      mini("CPU", `${sw.cpu ?? "–"}<small>%</small>`, `memoria ${sw.mem?.toFixed(0) ?? "–"}%`),
      mini("Temperatura", `${Math.max(...(sw.temps || [0]))}<small> °C</small>`, "la más alta"),
    ].join("")}</div><div class="puertos mini-puertos">${fis.map((p) => `<span class="p ${p.up ? "up" : ""} ${p.admin ? "" : "off"}" title="${esc(p.nombre)}${p.alias ? " · " + esc(p.alias) : ""}"></span>`).join("")}</div>`;
  } else $("#d-cisco").innerHTML = `<div class="d-vacio">Sin datos SNMP del switch${sw?.error ? ` (${esc(sw.error)})` : ""}</div>`;

  // alertas
  const lista = agruparAlertas(ESTADO.nodos, false).slice(0, 6);
  $("#d-alertas").innerHTML = lista.length ? `<ul class="d-al">${lista.map((g) =>
    `<li class="${g.nivel}" data-id="${esc(g.nodo.id)}"><span class="punto" style="background:${COLOR[g.nivel]}"></span><b>${esc(g.nodo.nombre)}</b><span>${g.alertas.map((a) => `<em class="d-al-l">${esc(a.texto)}</em>`).join("")}</span></li>`).join("")}</ul>`
    : '<div class="d-vacio ok">✓ Todo en orden</div>';
  $("#d-alertas").querySelectorAll("li").forEach((li) => li.addEventListener("click", () => abrir(li.dataset.id, li)));
}

function pintarGpusInicio() {
  for (const id of ["work", "imac"]) {
    const n = ESTADO.nodos.find((n) => n.id === id), rep = n?.reporte;
    const gpus = rep?.gpus || n?.gpus || [];
    const reciente = !!rep?.recibido && Date.now() / 1000 - rep.recibido <= 95;
    const medida = (v, unidad, dec = 0) => Number.isFinite(v) ? `${v.toFixed(dec)}<small> ${unidad}</small>` : "—";
    const mini = (k, v) => `<div class="mini"><div class="k">${k}</div><div class="v">${v}</div></div>`;
    $("#d-gpu-" + id).innerHTML = gpus.length ?
      `<div class="gpu-estado ${reciente ? "ok" : "aviso"}">${reciente ? "Lectura reciente" : "Sin datos recientes · última lectura"}${rep?.recibido ? ` · ${hace(rep.recibido)}` : ""}</div>` +
      gpus.map((g) => `<div class="gpu-bloque"><div class="gpu-nombre">${esc(g.nombre)}</div><div class="minis">${[
        mini("Uso GPU", medida(g.util, "%")),
        mini("VRAM", Number.isFinite(g.vram_usada) && Number.isFinite(g.vram_total) ? `${(g.vram_usada / 1024).toFixed(1)}<small> / ${(g.vram_total / 1024).toFixed(1)} GiB</small>` : "—"),
        mini("Temperatura", medida(g.temp, "°C")),
        mini("Consumo", medida(g.watts, "W", 1)),
      ].join("")}</div></div>`).join("") : '<div class="d-vacio">Sin datos de GPU recibidos del agente</div>';
  }
}

function pintarRouterInicio() {
  const router = ESTADO.nodos.find((n) => n.id === "cisco-2901");
  const datos = router?.snmp;
  if (!datos || datos.error) {
    $("#d-router").innerHTML = `<div class="d-vacio">Sin datos SNMP del router${datos?.error ? ` (${esc(datos.error)})` : ""}</div>`;
    return;
  }
  // Interfaces físicas del 2901: Gi0/0, Gi0/1…; excluir subinterfaces VLAN.
  const puertos = (datos.puertos || []).filter((p) => /^(Gi|Te|Fa|Fo|Tw|Ap)\d+(?:\/\d+)+$/.test(p.nombre));
  const temperaturas = (datos.temps || []).filter(Number.isFinite);
  const porcentaje = (v) => Number.isFinite(v) ? `${v.toFixed(0)}<small>%</small>` : "–";
  const mini = (k, v, sub) => `<div class="mini"><div class="k">${k}</div><div class="v">${v}</div><div class="s">${sub}</div></div>`;
  $("#d-router").innerHTML = `<div class="minis">${[
    mini("Interfaces activas", `${puertos.filter((p) => p.up).length}<small>/ ${puertos.length}</small>`, "con enlace físico"),
    mini("CPU", porcentaje(datos.cpu), "media de 5 minutos"),
    mini("Memoria", porcentaje(datos.mem), "RAM utilizada"),
    mini("Encendido", datos.uptime == null ? "–" : duracion(datos.uptime), "desde el último reinicio"),
    mini("Temperatura", temperaturas.length ? `${Math.max(...temperaturas)}<small> °C</small>` : "–", temperaturas.length ? "sensor más caliente" : "sin lectura del sensor"),
  ].join("")}</div><div class="puertos mini-puertos">${puertos.map((p) => `<span class="p ${p.up ? "up" : ""} ${p.admin ? "" : "off"}" title="${esc(p.nombre)}${p.alias ? " · " + esc(p.alias) : ""}"></span>`).join("")}</div>`;
}

async function cargarPanorama() {
  ultPanorama = Date.now();
  try { PANORAMA = await api(`api/panorama?horas=${horasDash}`); } catch { return; }
  try { SVHIST = await api("api/servicios_historia"); } catch {}
  pintarGraficasInicio();
  if (vistaActual() === "equipos") pintarTarjetas();
}

function pintarGraficasInicio() {
  $("#rango-dash").innerHTML = RANGOS_DASH.map(([h, t]) => `<button data-h="${h}" class="${h === horasDash ? "activo" : ""}">${t}</button>`).join("");
  $("#rango-dash").querySelectorAll("button").forEach((b) => b.addEventListener("click", () => { horasDash = +b.dataset.h; cargarPanorama(); }));
  if (!PANORAMA) return;
  $("#dash-nota").textContent = `tramos de ${PANORAMA.paso >= 3600 ? PANORAMA.paso / 3600 + " h" : Math.round(PANORAMA.paso / 60) + " min"}`;
  const seguro = (f) => { try { f(); } catch (e) { console.error("gráfica:", e); } };
  seguro(() => mapaCalor($("#d-calor"), PANORAMA));
  seguro(() => grafLinea($("#d-ping"), PANORAMA, "vps", [{ k: "ping", nombre: "Latencia" }], (v) => v.toFixed(v < 10 ? 1 : 0) + " ms"));
  seguro(() => grafLinea($("#d-trafico"), PANORAMA, "vps", [{ k: "rx", nombre: "Recibe" }, { k: "tx", nombre: "Envía" }], bits));
  seguro(() => grafLinea($("#d-watts"), PANORAMA, "dl380", [{ k: "watts", nombre: "Consumo" }], (v) => v.toFixed(0) + " W", "0 W: el servidor ha estado apagado todo el periodo"));
}

function mapaCalor(cont, P) {
  const nombre = (id) => ESTADO.nodos.find((n) => n.id === id)?.nombre;
  const filas = Object.entries(P.hosts).filter(([h, s]) => nombre(h) && s.some((p) => p.cpu != null))
    .map(([h, s]) => ({ h, nombre: nombre(h), v: new Map(s.filter((p) => p.cpu != null).map((p) => [p.t, p.cpu])) }))
    .sort((a, b) => a.nombre.localeCompare(b.nombre));
  if (!filas.length) { cont.innerHTML = '<div class="d-vacio">Sin datos en este periodo</div>'; return; }
  const cols = Math.round((P.hasta - P.desde) / P.paso) + 1;
  const W = cont.clientWidth, L = 118, F = 18, ALTO = filas.length * F + 22;
  const cw = (W - L - 4) / cols;
  let s = "";
  filas.forEach((f, i) => {
    const y = i * F;
    s += `<text class="hc-et" x="${L - 10}" y="${y + F / 2 + 4}" text-anchor="end">${esc(f.nombre.length > 15 ? f.nombre.slice(0, 14) + "…" : f.nombre)}</text>`;
    s += `<rect class="hc-pista" x="${L}" y="${y + 1}" width="${W - L - 4}" height="${F - 2}" rx="3"/>`;
    for (const [t, v] of f.v) {
      const j = Math.round((t - P.desde) / P.paso);
      if (j < 0 || j >= cols) continue;
      s += `<rect x="${(L + j * cw).toFixed(1)}" y="${y + 1}" width="${Math.max(cw - 1, 1).toFixed(1)}" height="${F - 2}" rx="${cw > 6 ? 2 : 0}" fill="${colorCpu(v)}" data-i="${i}" data-t="${t}" data-v="${v.toFixed(1)}"/>`;
    }
  });
  marcasTiempo(P).forEach((t, k, a) =>
    s += `<text class="hc-eje" x="${L + ((W - L - 4) * (t - P.desde)) / (P.hasta - P.desde)}" y="${ALTO - 4}" text-anchor="${k === 0 ? "start" : k === a.length - 1 ? "end" : "middle"}">${horaEje(t)}</text>`);
  cont.innerHTML = `<svg class="calor" width="${W}" height="${ALTO}" viewBox="0 0 ${W} ${ALTO}">${s}</svg>`;
  const svg = cont.firstChild;
  svg.addEventListener("mousemove", (e) => {
    const d = e.target.dataset;
    if (d.v == null) return ocultarTip();
    mostrarTip(e, `<b>${esc(filas[d.i].nombre)}</b><div>${horaTip(+d.t)}</div><div class="tv">CPU <b>${(+d.v).toFixed(0)}%</b></div>`);
  });
  svg.addEventListener("mouseleave", ocultarTip);
  $("#leyenda-calor").innerHTML = TRAMOS.map((x, i) => `<span style="background:${RAMPA[i]}" title="≥ ${x}%"></span>`).join("") +
    '<em>0%</em><em class="dcha">90%+</em>';
}

function grafLinea(cont, P, host, series, fmt, vacio) {
  const pts = (P.hosts[host] || []).filter((p) => series.some((s) => p[s.k] != null));
  if (pts.length < 2) { cont.innerHTML = '<div class="d-vacio">Sin datos en este periodo</div>'; return; }
  const W = cont.clientWidth, H = 170, m = { l: 56, r: 10, t: series.length > 1 ? 26 : 10, b: 22 };
  const mayor = Math.max(...pts.flatMap((p) => series.map((s) => p[s.k] ?? 0)));
  if (!(mayor > 0)) { cont.innerHTML = `<div class="d-vacio">${vacio || "Siempre a 0 en este periodo"}</div>`; return; }
  const max = maxBonito(mayor * 1.05);
  const X = (t) => m.l + ((W - m.l - m.r) * (t - P.desde)) / Math.max(1, P.hasta - P.desde);
  const Y = (v) => H - m.b - ((H - m.t - m.b) * Math.min(v, max)) / max;
  let s = "";
  [0, 0.5, 1].forEach((f) => s += `<line class="lg-rej" x1="${m.l}" x2="${W - m.r}" y1="${Y(max * f)}" y2="${Y(max * f)}"/><text class="lg-eje" x="${m.l - 8}" y="${Y(max * f) + 4}" text-anchor="end">${f ? fmt(max * f) : "0"}</text>`);
  marcasTiempo(P, 4).forEach((t, k, a) => s += `<text class="lg-eje" x="${X(t)}" y="${H - 5}" text-anchor="${k === 0 ? "start" : k === a.length - 1 ? "end" : "middle"}">${horaEje(t)}</text>`);
  series.forEach((se, i) => {
    // tramos continuos: un hueco de más de 1,5 pasos corta la línea
    const tramos = [];
    for (const p of pts) {
      if (p[se.k] == null) continue;
      const ult = tramos.at(-1);
      if (ult && p.t - ult.at(-1).t <= P.paso * 1.5) ult.push(p); else tramos.push([p]);
    }
    for (const tr of tramos) {
      const d = tr.map((p, j) => `${j ? "L" : "M"}${X(p.t).toFixed(1)},${Y(p[se.k]).toFixed(1)}`).join("");
      if (series.length === 1 && tr.length > 1) s += `<path class="lg-area" d="${d}L${X(tr.at(-1).t).toFixed(1)},${Y(0)}L${X(tr[0].t).toFixed(1)},${Y(0)}Z" fill="url(#deg-${cont.id})"/>`;
      s += tr.length > 1 ? `<path d="${d}" fill="none" stroke="${SERIE[i]}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>`
        : `<circle cx="${X(tr[0].t)}" cy="${Y(tr[0][se.k])}" r="2" fill="${SERIE[i]}"/>`;
    }
  });
  const leyenda = series.length > 1 ? series.map((se, i) => `<g transform="translate(${m.l + i * 90},6)"><rect width="14" height="3" y="5" rx="1.5" fill="${SERIE[i]}"/><text class="lg-ley" x="20" y="10">${se.nombre}</text></g>`).join("") : "";
  cont.innerHTML = `<svg width="${W}" height="${H}" viewBox="0 0 ${W} ${H}">
    <defs><linearGradient id="deg-${cont.id}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${SERIE[0]}" stop-opacity=".28"/><stop offset="1" stop-color="${SERIE[0]}" stop-opacity="0"/></linearGradient></defs>
    ${leyenda}${s}<line class="lg-cruz" y1="${m.t}" y2="${H - m.b}" visibility="hidden"/>${series.map((_, i) => `<circle class="lg-punto" r="4" fill="${SERIE[i]}" visibility="hidden"/>`).join("")}
    <rect x="${m.l}" y="0" width="${W - m.l - m.r}" height="${H}" fill="transparent"/></svg>`;
  const svg = cont.firstChild, cruz = svg.querySelector(".lg-cruz"), puntos = svg.querySelectorAll(".lg-punto");
  svg.addEventListener("mousemove", (e) => {
    const x = e.clientX - svg.getBoundingClientRect().left;
    const t = P.desde + ((x - m.l) / (W - m.l - m.r)) * (P.hasta - P.desde);
    const p = pts.reduce((a, b) => (Math.abs(b.t - t) < Math.abs(a.t - t) ? b : a));
    if (Math.abs(p.t - t) > P.paso * 1.5) { cruz.setAttribute("visibility", "hidden"); puntos.forEach((c) => c.setAttribute("visibility", "hidden")); return ocultarTip(); }
    cruz.setAttribute("x1", X(p.t)); cruz.setAttribute("x2", X(p.t)); cruz.setAttribute("visibility", "visible");
    series.forEach((se, i) => {
      const c = puntos[i];
      if (p[se.k] == null) return c.setAttribute("visibility", "hidden");
      c.setAttribute("cx", X(p.t)); c.setAttribute("cy", Y(p[se.k])); c.setAttribute("visibility", "visible");
    });
    mostrarTip(e, `<div>${horaTip(p.t)}</div>${series.map((se, i) => p[se.k] == null ? "" :
      `<div class="tv"><span class="sw" style="background:${SERIE[i]}"></span>${se.nombre} <b>${fmt(p[se.k])}</b></div>`).join("")}`);
  });
  svg.addEventListener("mouseleave", () => { ocultarTip(); cruz.setAttribute("visibility", "hidden"); puntos.forEach((c) => c.setAttribute("visibility", "hidden")); });
}
let redimension;
window.addEventListener("resize", () => { clearTimeout(redimension); redimension = setTimeout(() => vistaActual() === "inicio" && pintarGraficasInicio(), 150); });

// ---------- piezas de gráficas para el inicio (adaptadas de nxui: sparkline, radial gauge, status panel) ----------
let SVHIST = null;   // uptime y eventos de los servicios (/api/servicios_historia)

// línea mini de tendencia con área; los huecos (null) cortan la línea. Sube desde la base al entrar en la vista.
function sparkline(vals, { color = "var(--acento)", max } = {}) {
  const v = vals.filter((x) => x != null);
  if (v.length < 2) return "";
  const W = 100, H = 28, hi = max ?? (Math.max(...v) || 1), lo = 0;
  const pts = vals.map((x, i) => (x == null ? null : [(i / (vals.length - 1)) * W, H - 2 - ((Math.min(x, hi) - lo) / (hi - lo || 1)) * (H - 4)]));
  let linea = "", area = "", tramo = [];
  const cerrar = () => {
    if (tramo.length > 1) {
      const d = tramo.map(([x, y], j) => `${j ? "L" : "M"}${x.toFixed(1)},${y.toFixed(1)}`).join("");
      linea += d;
      area += `${d}L${tramo.at(-1)[0].toFixed(1)},${H}L${tramo[0][0].toFixed(1)},${H}Z`;
    }
    tramo = [];
  };
  pts.forEach((p) => (p ? tramo.push(p) : cerrar()));
  cerrar();
  return `<svg class="spark" viewBox="0 0 ${W} ${H}" preserveAspectRatio="none" style="--c:${color}" aria-hidden="true">
    <path class="sp-area" d="${area}"/><path class="sp-linea" d="${linea}" vector-effect="non-scaling-stroke"/></svg>`;
}

// medidor de 270° con color por umbral (verde < 75 %, ámbar < 90 %, rojo); el arco y el número se animan entre refrescos
const ARCO = 188.5;   // 270° de una circunferencia de radio 40
function medidor(id, etiqueta, pct, texto) {
  if (pct == null || isNaN(pct)) return `<div class="medidor vacio"><div class="m-et">${etiqueta}</div><div class="m-sub">${texto || "sin datos"}</div></div>`;
  pct = Math.max(0, Math.min(100, pct));
  const nivel = pct >= 90 ? "critico" : pct >= 75 ? "aviso" : "ok";
  return `<div class="medidor ${nivel}" title="${etiqueta}: ${pct.toFixed(1)} %">
    <svg viewBox="0 0 100 100" aria-hidden="true">
      <circle class="m-pista" cx="50" cy="50" r="40" transform="rotate(135 50 50)"/>
      <circle class="m-valor" cx="50" cy="50" r="40" transform="rotate(135 50 50)" style="stroke-dashoffset:${(ARCO * (1 - pct / 100)).toFixed(1)}"
        data-n="m:${id}" data-v="${pct.toFixed(1)}" data-arco="1"/>
    </svg>
    <div class="m-num"><b data-n="mt:${id}" data-v="${pct.toFixed(0)}">${pct.toFixed(0)}</b><small>%</small></div>
    <div class="m-et">${etiqueta}</div><div class="m-sub">${texto}</div></div>`;
}

function pintarCapacidad() {
  const N = (id) => ESTADO.nodos.find((n) => n.id === id);
  const almacen = (id) => (N(id)?.reporte?.proxmox?.almacenamiento || []).find((a) => a.nombre === "local-lvm");
  const disco = (id, punto) => (N(id)?.reporte?.discos || []).find((d) => d.punto === punto);
  const uso = (x, campoUsado = "usado") => (x ? [pct(x[campoUsado], x.total), `${bytes(x[campoUsado])} de ${bytes(x.total)}`] : [null, ""]);
  const il = N("dl380")?.ilo_datos, poe = N("cisco-3650")?.snmp?.poe;
  const FUENTE_W = 750;   // cada fuente del DL380 (redundantes: el servidor tiene que caber en una)
  const m = [
    ...ESTADO.nodos.filter((n) => n.tipo === "hipervisor" || n.reporte?.proxmox)
      .map((n) => [n.id, `${n.nombre} · VMs y LXC`, ...uso(almacen(n.id))]),
    ["datos", "/mnt/datos", ...uso(disco("work", "/mnt/datos"))],
    ["vps", "VPS IONOS", ...uso(disco("vps", "/"))],
    ["w", "Consumo DL380", il ? (il.encendido === "On" ? pct(il.watts, FUENTE_W) : 0) : null, il ? (il.encendido === "On" ? `${il.watts} W de ${FUENTE_W} W` : "apagado") : ""],
    ["poe", "PoE del switch", poe ? pct(poe.uso, poe.total) : null, poe ? `${poe.uso} W de ${poe.total} W` : "sin SNMP del switch"],
  ];
  $("#d-capacidad").innerHTML = `<div class="medidores">${m.map(([id, et, p, tx]) => medidor(id, et, p, tx)).join("")}</div>`;
  animarNumeros($("#d-capacidad"));
}

// «¿Dónde cabe?» (idea de Magnitude: perfilar el equipo antes de lanzar). Libre = total − usado de lo que
// reporta el agente; en los hipervisores el disco es local-lvm (donde van VMs y LXC). Kaggle es fijo.
const GB = 1024 ** 3;
const TRABAJOS = [   // [nombre, RAM GB, disco GB, VRAM GB]
  ["LXC nuevo", 1, 8, 0],
  ["VM de clase", 4, 32, 0],
  ["Render Wan/SeedVR2", 16, 20, 10],
];
function pintarDondeCabe() {
  const filas = ESTADO.nodos.filter((n) => n.online && n.reporte && (n.tipo === "hipervisor" || n.reporte.proxmox || n.tipo === "pc"))
    .map((n) => {
      const r = n.reporte, lvm = (r.proxmox?.almacenamiento || []).find((a) => a.nombre === "local-lvm");
      const d = lvm || r.discos.find((x) => x.punto === "/") || r.discos[0];
      const g = (r.gpus || [])[0];
      return { n, ram: (r.memoria.total - r.memoria.usada) / GB, disco: d ? (d.total - (d.usado ?? 0)) / GB : null,
        vram: g ? (g.vram_total - g.vram_usada) / 1024 : null };
    });
  const fmt = (v) => (v == null ? "—" : v >= 100 ? `${v.toFixed(0)} GB` : `${v.toFixed(1)} GB`);
  const cabe = (f, [, ram, disco, vram]) => f.ram >= ram && (f.disco ?? 0) >= disco && (!vram || (f.vram ?? 0) >= vram);
  const sello = (ok, t) => `<span class="cabe ${ok ? "si" : "no"}" title="${esc(t)}">${ok ? "Cabe" : "No"}</span>`;
  const cab = `<div class="cabe-fila cabe-cab"><span>Equipo</span><span>RAM libre</span><span>Disco libre</span><span>VRAM libre</span>${TRABAJOS.map(([t, r, d, v]) => `<span title="${r} GB RAM · ${d} GB disco${v ? ` · ${v} GB VRAM` : ""}">${t}</span>`).join("")}</div>`;
  const cuerpo = filas.map((f) => `<div class="cabe-fila u-fila" data-id="${esc(f.n.id)}"><span class="u-nombre">${esc(f.n.nombre)}</span><span>${fmt(f.ram)}</span><span>${fmt(f.disco)}</span><span>${fmt(f.vram)}</span>${TRABAJOS.map((t) => sello(cabe(f, t), t[0])).join("")}</div>`).join("");
  const kaggle = `<div class="cabe-fila cabe-kaggle"><span class="u-nombre">Kaggle</span><span>29 GB</span><span>—</span><span>2×16 GB</span><span>—</span><span>—</span>${sello(true, "2×T4, cuota semanal; para dar descanso a work")}</div>`;
  $("#d-cabe").innerHTML = `<div class="cabe-tabla">${cab}${cuerpo}${kaggle}</div>`;
  $("#d-cabe").querySelectorAll(".u-fila").forEach((x) => x.addEventListener("click", () => abrir(x.dataset.id, x)));
}

// Diagnóstico (idea de `claw doctor`): ¿le llegan al panel datos frescos de cada fuente? Un equipo que no
// responde al ping está apagado (gris), no roto; lo roto es la fuente que calla con el equipo encendido.
function diagnostico(e, ahora) {
  const fil = [], edad = (ts) => ahora - (ts || 0);
  const min = (s) => (s < 120 ? `${Math.round(s)} s` : s < 7200 ? `${Math.round(s / 60)} min` : s < 172800 ? `${Math.round(s / 3600)} h` : `${Math.round(s / 86400)} días`);
  const vivo = (n) => !!n.ping?.ok;
  const desfase = edad(e.ts);
  fil.push(Math.abs(desfase) > 60
    ? ["aviso", "Reloj", `El navegador y el panel difieren ${min(Math.abs(desfase))}: los «hace X» no son fiables`, "ssh panel timedatectl"]
    : ["ok", "Reloj", "Navegador y panel en hora", ""]);
  const conPing = e.nodos.filter((n) => n.ping);
  fil.push(conPing.length ? ["ok", "Ping", `${conPing.length} equipos con ping reciente`, ""]
    : ["critico", "Ping", "Ningún equipo tiene ping en los últimos 2 min: el bucle de ping está parado", "ssh panel systemctl restart infra-panel"]);
  const ag = e.nodos.filter((n) => n.agente === true), viejo = (n) => !n.reporte?.recibido || edad(n.reporte.recibido) > 95;
  const caidos = ag.filter((n) => viejo(n) && vivo(n)), apagados = ag.filter((n) => viejo(n) && !vivo(n));
  fil.push(caidos.length
    ? ["critico", "Agentes", `Sin datos con el equipo encendido: ${caidos.map((n) => `${n.nombre} (${n.reporte?.recibido ? min(edad(n.reporte.recibido)) : "nunca"})`).join(", ")}`, `ssh ${caidos[0].id} systemctl restart infra-agente`]
    : ["ok", "Agentes", `${ag.length - apagados.length} de ${ag.length} al día`, ""]);
  if (apagados.length) fil.push(["apagado", "Agentes", `Apagados: ${apagados.map((n) => `${n.nombre} (${n.reporte?.recibido ? min(edad(n.reporte.recibido)) : "nunca"})`).join(", ")}`, ""]);
  // fuentes que lee el propio panel: [título, campo, segundos antes de darla por parada, arreglo]
  for (const [tit, campo, max, arreglo] of [["SNMP", "snmp", 180, "revisar la ACL PANEL-SNMP y la comunidad"], ["iLO", "ilo_datos", 180, "ilo.json en /opt/infra-panel/datos"], ["SMART", "smart", 900, "Scrutiny en el DL380"]]) {
    for (const n of e.nodos.filter((x) => x[campo])) {
      const d = n[campo];
      if (d.error && !vivo(n)) fil.push(["apagado", tit, `${n.nombre}: equipo apagado`, ""]);
      else if (d.error) fil.push(["critico", tit, `${n.nombre}: ${d.error}`, arreglo]);
      else if (edad(d.ts) > max) fil.push(["aviso", tit, `${n.nombre}: última lectura hace ${min(edad(d.ts))}`, "ssh panel journalctl -u infra-panel -n 50"]);
      else fil.push(["ok", tit, `${n.nombre}: lectura hace ${min(edad(d.ts))}`, ""]);
    }
  }
  const w = e.wazuh?.recibido ? edad(e.wazuh.recibido) : null;
  if (Object.hasOwn(e,"wazuh")) fil.push(w == null ? ["aviso", "Wazuh", "Nunca ha llegado el resumen de alertas", "token «wazuh» en agentes.json"]
    : w > 3600 ? ["critico", "Wazuh", `Resumen de alertas parado: último hace ${min(w)}`, "ssh wazuh: revisar el envío a /api/wazuh"]
    : w > 900 ? ["aviso", "Wazuh", `Resumen de alertas con retraso: hace ${min(w)}`, "ssh wazuh: revisar el envío a /api/wazuh"]
    : ["ok", "Wazuh", `Resumen de alertas hace ${min(w)}`, ""]);
  return fil;
}
// Parches por riesgo (idea de Action1): equipos ordenados por vulnerabilidades graves, con lo que falta por hacer
function filasRiesgo(e) {
  const v = e.wazuh?.vulns || {};
  return e.nodos.filter((n) => v[n.id] || n.reporte?.actualizaciones?.reinicio || n.reporte?.actualizaciones?.pendientes)
    .map((n) => ({ n, c: v[n.id] || {}, a: n.reporte?.actualizaciones || {} }))
    .sort((x, y) => (y.c.Critical || 0) - (x.c.Critical || 0) || (y.c.High || 0) - (x.c.High || 0) || (y.a.pendientes || 0) - (x.a.pendientes || 0));
}
function pintarRiesgo() {
  const cont = $("#d-riesgo");
  if (!cont) return;
  if (!ESTADO.wazuh?.vulns) { cont.innerHTML = '<div class="d-vacio">Esperando el recuento de vulnerabilidades de Wazuh (llega cada 5 min)</div>'; return; }
  const fil = filasRiesgo(ESTADO), crit = fil.filter((f) => f.c.Critical).length, rein = fil.filter((f) => f.a.reinicio);
  cont.innerHTML = `<div class="sp-global ${crit ? "critico" : rein.length ? "aviso" : "ok"}"><span class="lampara ${crit ? "critico" : rein.length ? "aviso" : "ok"}"></span>${crit ? `${crit} ${crit === 1 ? "equipo" : "equipos"} con CVE críticos` : "Ningún CVE crítico"}${rein.length ? ` · esperan reinicio: ${rein.map((f) => esc(f.n.nombre)).join(", ")}` : ""}</div>` +
    tabla([
      { t: "Equipo", f: (f) => `<a href="#" data-abrir="${esc(f.n.id)}">${esc(f.n.nombre)}</a>` },
      { t: "Crítica", num: 1, f: (f) => (f.c.Critical ? `<b style="color:var(--critico)">${f.c.Critical}</b>` : "") },
      { t: "Alta", num: 1, f: (f) => f.c.High || "" },
      { t: "Media", num: 1, f: (f) => f.c.Medium || "" },
      { t: "Pendientes", num: 1, f: (f) => f.a.pendientes || "" },
      { t: "Reinicio", f: (f) => (f.a.reinicio ? '<span class="ins aviso">pendiente</span>' : "") },
    ], fil.slice(0, 15));
  cont.querySelectorAll("[data-abrir]").forEach((a) => a.addEventListener("click", (ev) => { ev.preventDefault(); abrir(a.dataset.abrir); pestana = "actualizaciones"; pintarDetalle(false); }));
}

function pintarDiagnostico() {
  const fil = diagnostico(ESTADO, Date.now() / 1000), malos = fil.filter(([s]) => s === "critico" || s === "aviso");
  const peor = malos.some(([s]) => s === "critico") ? "critico" : malos.length ? "aviso" : "ok";
  $("#d-diag").innerHTML = `<div class="sp-global ${peor}"><span class="lampara ${peor}"></span>${malos.length ? `${malos.length} ${malos.length === 1 ? "fuente con fallo" : "fuentes con fallo"}` : "Todas las fuentes al día"}</div>
    <div class="diag-lista">${fil.map(([s, t, d, a]) => `<div class="diag-fila"><span class="lampara ${s}"></span><b>${esc(t)}</b><span>${esc(d)}</span>${a ? `<code title="Cómo arreglarlo">${esc(a)}</code>` : "<span></span>"}</div>`).join("")}</div>`;
}

function pintarEstadoServicios() {
  const servs = (ESTADO.servicios || []).flatMap((g) => g.servicios);
  if (!servs.length) return;
  const caidos = servs.filter((s) => saludServicio(s)[0] === "critico");
  const nombre = Object.fromEntries(servs.map((s) => [s.id, s.nombre]));
  const up = (s) => SVHIST?.uptime?.[s.id]?.h24;
  const hora = (t) => new Date(t * 1000).toLocaleString("es-ES", { weekday: "short", hour: "2-digit", minute: "2-digit" });
  $("#d-servicios").innerHTML = `
    <div class="sp-global ${caidos.length ? "critico" : "ok"}"><span class="lampara"></span>${caidos.length ? `${caidos.length} sin responder: ${caidos.map((s) => esc(s.nombre)).join(", ")}` : "Todo operativo"}</div>
    <div class="sp-lista">${servs.map((s) => {
      const [sal, texto] = saludServicio(s), u = up(s);
      return `<${s.url ? "a" : "div"} class="sp-fila"${s.url ? ` href="${esc(s.url)}" target="_blank" rel="noopener"` : ""} title="${esc(texto)}">
        <span class="lampara ${sal}"></span><span class="sp-nombre">${esc(s.nombre)}</span>
        <span class="sp-ms">${s.estado?.ok ? s.estado.ms + " ms" : esc(texto)}</span>
        <span class="sp-up">${u == null ? "—" : u.toFixed(u >= 99.95 ? 0 : 1) + " %"}</span></${s.url ? "a" : "div"}>`;
    }).join("")}</div>
    <div class="sp-log"><div class="sp-log-tit">Últimos cambios</div>${(SVHIST?.eventos || []).slice(0, 6).map((e) =>
      `<div class="sp-ev ${e.ok ? "ok" : "critico"}"><span class="mono">${hora(e.ts)}</span><b>${esc(nombre[e.id] || e.id)}</b><span>${e.ok ? "vuelve a responder" : "deja de responder"}</span></div>`).join("")
      || '<div class="sp-ev vacio">Sin cambios registrados todavía (el historial empezó el 28/10)</div>'}</div>`;
}

// donut de alertas de Wazuh por gravedad (adaptado del donut de nxui): se dibuja en sentido horario y el total cuenta
const GRAVEDADES = [["media", "Media", "var(--aviso)", "nivel 7–9"], ["alta", "Alta", "var(--serio)", "nivel 10–12"], ["critica", "Crítica", "var(--critico)", "nivel 13+"]];
let donutVisto = false;
function pintarWazuh() {
  const w = ESTADO.wazuh, cont = $("#d-wazuh");
  if (!w) { cont.innerHTML = '<div class="d-vacio">Esperando el primer resumen de Wazuh (llega cada 5 min)</div>'; return; }
  const seg = GRAVEDADES.map(([k, t, c, d]) => ({ k, t, c, d, n: w.niveles?.[k] || 0 }));
  const total = seg.reduce((a, s) => a + s.n, 0);
  const C = 2 * Math.PI * 40, HUECO = total && seg.filter((s) => s.n).length > 1 ? 2 : 0;
  let acum = 0;
  const arcos = seg.filter((s) => s.n).map((s) => {
    const largo = (s.n / total) * C, a = `<circle class="dn-seg" cx="50" cy="50" r="40" stroke="${s.c}" data-k="${s.k}"
      stroke-dasharray="${Math.max(largo - HUECO, 0.5).toFixed(2)} ${C.toFixed(2)}" stroke-dashoffset="${(-acum).toFixed(2)}" transform="rotate(-90 50 50)"><title>${s.t}: ${s.n}</title></circle>`;
    acum += largo;
    return a;
  }).join("");
  const maxEq = Math.max(1, ...(w.equipos || []).map(([, n]) => n));
  const hace = Math.round((Date.now() / 1000 - w.recibido) / 60);
  cont.innerHTML = `
    <div class="dn">
      <div class="dn-grafico"><svg viewBox="0 0 100 100" aria-label="Alertas importantes por gravedad">
        <circle cx="50" cy="50" r="40" class="dn-pista"/>${arcos}</svg>
        <div class="dn-centro"><b data-n="wz:total" data-v="${total}">${total}</b><span>importantes</span></div></div>
      <div class="dn-leyenda">${seg.map((s) => `<div class="dn-item" data-k="${s.k}"><span class="dn-color" style="background:${s.c}"></span>
        <span>${s.t} <small>${s.d}</small></span><b>${s.n}</b></div>`).join("")}
        <div class="dn-nota">${w.total.toLocaleString("es-ES")} eventos en 24 h · ${(w.niveles?.baja || 0).toLocaleString("es-ES")} de nivel bajo</div></div>
    </div>
    <div class="dn-detalle">
      <div><div class="sp-log-tit">Por equipo</div>${(w.equipos || []).map(([e, n]) =>
        `<div class="dn-barra"><span>${esc(e)}</span><div class="pista"><div style="width:${(100 * n / maxEq).toFixed(0)}%"></div></div><b>${n}</b></div>`).join("") || '<div class="ayuda">—</div>'}</div>
      <div><div class="sp-log-tit">Reglas más repetidas</div>${(w.reglas || []).map(([r, n]) =>
        `<div class="dn-regla"><b>${n}</b><span title="${esc(r)}">${esc(r)}</span></div>`).join("") || '<div class="ayuda">—</div>'}</div>
    </div>
    <div class="dn-pie">Actualizado hace ${hace <= 0 ? "menos de 1" : hace} min · <a href="${esc(perfil.wazuh)}" target="_blank" rel="noopener">abrir Wazuh ↗</a></div>`;
  // resaltar un tramo al pasar por la leyenda
  cont.querySelectorAll(".dn-item").forEach((it) => {
    it.addEventListener("mouseenter", () => cont.querySelectorAll(".dn-seg").forEach((s) => s.classList.toggle("tenue", s.dataset.k !== it.dataset.k)));
    it.addEventListener("mouseleave", () => cont.querySelectorAll(".dn-seg").forEach((s) => s.classList.remove("tenue")));
  });
  // barrido en sentido horario la primera vez que se ve
  if (!donutVisto && window.gsap && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
    donutVisto = true;
    cont.querySelectorAll(".dn-seg").forEach((s, i) => {
      const [largo] = s.getAttribute("stroke-dasharray").split(" ");
      gsap.fromTo(s, { attr: { "stroke-dasharray": `0 ${C}` } }, { attr: { "stroke-dasharray": `${largo} ${C}` }, duration: 0.9, delay: 0.15 * i, ease: "power2.out" });
    });
  }
  animarNumeros(cont);
}

// ---------- ciclo ----------
async function refrescar() {
  try {
    ESTADO = await api("api/estado");
    if (!perfil.rol) configurar(await api("api/perfil"));
    try { window.pintarRedes?.(ESTADO.redes); } catch (e) { console.error("tarjeta Redes:", e); }   // un fallo aquí no debe impedir que cargue el panel
  } catch { return; }
  $("#login").hidden = true;
  $("#app").hidden = false;
  pintarResumen();
  pintarContadores();
  mostrarVista();
  pintarTopologia();
  pintarAlertas();
  if (Date.now() > animandoHasta) pintarTarjetas();
  pintarAccesos();
  if (vistaActual() === "red") cargarRed();
  pintarServicios();
  if (vistaActual() === "equipos" && Date.now() - ultPanorama > 60000) cargarPanorama();
  if (vistaActual() === "inicio") {
    if (Date.now() - ultPanorama > 60000) cargarPanorama();
    try { pintarInicio(); } catch (e) { console.error("Inicio:", e); }
  }
  if (seleccionado) pintarDetalle(false);
}

function mostrarLogin() {
  $("#app").hidden = true;
  perfil = {}; vistaPrevia = null;
  $("#v-ajustes").replaceChildren();
  $("#v-informe").replaceChildren();
  $("#login").hidden = false;
  $("#clave").focus();
}

$("#form-login").addEventListener("submit", async (e) => {
  e.preventDefault();
  const r = await fetch("api/login", { method: "POST", body: JSON.stringify({ usuario: $("#usuario").value, clave: $("#clave").value }) });
  if (r.ok) { $("#clave").value = ""; $("#login-error").textContent = ""; refrescar(); }
  else $("#login-error").textContent = r.status === 429 ? "Demasiados intentos. Espera cinco minutos." : "Clave incorrecta";
});
$("#salir").addEventListener("click", async () => { await fetch("api/logout", { method: "POST" }); mostrarLogin(); });
$("#cerrar").addEventListener("click", cerrar);
$("#velo").addEventListener("click", cerrar);
document.addEventListener("keydown", (e) => e.key === "Escape" && cerrar());
let ultGraf = 0;
setInterval(() => {
  refrescar().then(() => {
    if (seleccionado && pestana === "resumen" && Date.now() - ultGraf > 60000) {
      ultGraf = Date.now();
      const n = ESTADO.nodos.find((x) => x.id === seleccionado);
      if (n && $("#graficas")) cargarGraficas(n);
    }
  });
}, 5000);
refrescar();
