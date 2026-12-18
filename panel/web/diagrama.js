// Pestaña «Diagrama»: diagrama de red al estilo de homelab-diagram (MIT, Goblinmine), con nuestros datos en vivo.
// Tarjetas con pestaña, fila de puertos real del switch (SNMP), hardware de los hipervisores, LXC/VM en columnas
// dentro de su host, cables ortogonales coloreados por red y con grosor por velocidad, y paneles de Redes y Leyenda.
// Se carga después de app.js y vistas.js: usa ESTADO, esc, abrir, hospedador y vistaActual.

// ---------- funciones puras (probadas en test_diagrama.cjs) ----------
const DG_COLOR_RED = { lan: "#58a6ff", lab2901: "#bc8cff", lablpi: "#3fb950", lablpi2: "#e3b341", wg: "#39c5cf", docker: "#2496ed" };
const DG_PALETA = ["#f778ba", "#f0883e", "#7ee787", "#a5d6ff"];
const DG_GROSOR = { 10000: 9.5, 5000: 5, 2500: 3.8, 1000: 2.4, 100: 1.4 };

const dgIpNum = (ip) => String(ip || "").split(".").reduce((a, b) => a * 256 + (+b || 0), 0) >>> 0;
function dgEnRed(ip, cidr) {
  if (!ip || !cidr || !/^\d+\.\d+\.\d+\.\d+$/.test(ip)) return false;
  const [base, bits] = cidr.split("/"), b = +bits;
  if (!(b >= 0 && b <= 32)) return false;
  const masc = b === 0 ? 0 : (0xffffffff << (32 - b)) >>> 0;
  return ((dgIpNum(ip) & masc) >>> 0) === ((dgIpNum(base) & masc) >>> 0);
}
// red de una IP: la más específica de las que la contienen
function dgRedDe(ip, redes) {
  return (redes || []).filter((r) => dgEnRed(ip, r.cidr)).sort((a, b) => +b.cidr.split("/")[1] - +a.cidr.split("/")[1])[0] || null;
}
function dgColorRed(r, redes) {
  if (!r) return "#8d9aab";
  if (DG_COLOR_RED[r.id]) return DG_COLOR_RED[r.id];
  const i = (redes || []).filter((x) => !DG_COLOR_RED[x.id]).findIndex((x) => x.id === r.id);
  return DG_PALETA[Math.max(0, i) % DG_PALETA.length];
}
// el último nombre de puerto Cisco de un texto («iLO · Gi3/0/22» → Gi3/0/22)
function dgPuerto(txt) {
  const m = String(txt || "").match(/(?:Gi|Te|Fa|Tw)\d+(?:\/\d+){1,2}/g);
  return m ? m[m.length - 1] : null;
}
const dgGrosor = (vel) => DG_GROSOR[+vel] || (vel ? Math.max(1.4, Math.min(9.5, 2.4 + Math.log10(+vel / 1000) * 7)) : 2.4);
// etiqueta corta de velocidad: 1000 → «1G», 100 → «100M»
const dgVel = (v) => (!v ? "" : +v >= 1000 ? `${+v / 1000}G` : `${v}M`);
const dgBytes = (b) => (b >= 1e12 ? `${(b / 1e12).toFixed(1)} TB` : b >= 1e9 ? `${Math.round(b / 1e9)} GB` : b >= 1e6 ? `${Math.round(b / 1e6)} MB` : "");

// Puertos del switch con lo que hay conectado en cada uno (nodos hijos por «enlace» y enlaces extra por su etiqueta).
function dgPuertosSwitch(sw, nodos, enlaces) {
  const puertos = (sw.snmp?.puertos || []).filter((p) => !/^Gi0\/0$/.test(p.nombre));   // Gi0/0 = gestión
  const destino = {};
  for (const n of nodos) {
    if (n.padre === sw.id) { const p = dgPuerto(n.enlace); if (p) (destino[p] ||= []).push({ id: n.id, vel: n.enlace_vel, cable: n.cable }); }
  }
  const subida = dgPuerto(sw.enlace);
  if (subida && sw.padre) (destino[subida] ||= []).push({ id: sw.padre, vel: sw.enlace_vel, subida: true });
  for (const e of enlaces || []) {
    if (e.tipo !== "fisico" || (e.a !== sw.id && e.b !== sw.id)) continue;
    const p = dgPuerto(e.etiqueta); if (!p) continue;
    (destino[p] ||= []).push({ id: e.a === sw.id ? e.b : e.a, clase: e.clase, etiqueta: e.etiqueta, extra: true });
  }
  return puertos.map((p, i) => ({ ...p, i, sfp: /^Gi\d+\/1\//.test(p.nombre) || /^Te/.test(p.nombre), num: p.nombre.split("/").pop(), con: destino[p.nombre] || [] }));
}

// Modelo del diagrama: filas y grupos sacados de la topología.
function dgModelo(E) {
  const nodos = E.nodos, porId = Object.fromEntries(nodos.map((n) => [n.id, n]));
  const hijos = (id) => nodos.filter((n) => n.padre === id);
  const nube = nodos.find((n) => n.tipo === "internet");
  const externos = nodos.filter((n) => n.tipo === "externo");
  const routers = nodos.filter((n) => n.tipo === "router" && (!n.padre || porId[n.padre]?.tipo === "internet"));
  const switches = nodos.filter((n) => n.tipo === "switch");
  const segunda = nodos.filter((n) => (n.tipo === "router" && !routers.includes(n)) || n.tipo === "wifi");
  const hipervisores = nodos.filter((n) => n.tipo === "hipervisor").sort((a, b) => (dgPuerto(a.enlace) || "").localeCompare(dgPuerto(b.enlace) || "", "es", { numeric: true }));
  const colocados = new Set([nube, ...externos, ...routers, ...switches, ...segunda, ...hipervisores].filter(Boolean).map((n) => n.id));
  // invitados: lo que se aloja en cada hipervisor (subiendo por vswitch)
  const invitados = {};
  for (const n of nodos) {
    if (n.tipo === "vswitch" || colocados.has(n.id)) continue;
    const h = hospedador(n, porId);
    if (h) { (invitados[h.id] ||= []).push(n); colocados.add(n.id); }
  }
  for (const n of nodos) if (n.tipo === "vswitch") colocados.add(n.id);
  // acceso: lo que cuelga de los switches y no es hipervisor; sus descendientes van como clientes dentro
  const acceso = switches.flatMap((s) => hijos(s.id)).filter((n) => !colocados.has(n.id));
  acceso.forEach((n) => colocados.add(n.id));
  const clientes = {};
  const bajar = (raiz, n) => hijos(n.id).forEach((h) => { if (colocados.has(h.id)) return; colocados.add(h.id); (clientes[raiz] ||= []).push(h); bajar(raiz, h); });
  [...acceso, ...segunda].forEach((n) => bajar(n.id, n));
  const sueltos = nodos.filter((n) => !colocados.has(n.id) && !["internet"].includes(n.tipo));
  return { nube, externos, routers, switches, segunda, hipervisores, invitados, acceso, clientes, sueltos, porId };
}

// ---------- pintado ----------
const DG_ICONO = { router: "router", switch: "switch", hipervisor: "server", servidor: "server", vm: "desktop", lxc: "container",
  pc: "desktop", movil: "phone", wifi: "antenna", extensor: "antenna", iot: "sbc", externo: "cloud", internet: "cloud", desconocido: "block", vswitch: "switch" };
const DG_TIPO = { router: "router", switch: "switch", hipervisor: "hipervisor", servidor: "servidor", vm: "VM", lxc: "LXC", pc: "equipo",
  movil: "móvil", wifi: "Wi-Fi", extensor: "punto de acceso", iot: "IoT", externo: "VPS", desconocido: "desconocido" };
const dgIco = (t, cls = "dg-ico") => `<img class="${cls}" src="diagrama/iconos/glyph-${DG_ICONO[t] || t || "block"}.svg" alt="">`;
const dgCorta = (ip) => (ip && /^192\.168\.1\./.test(ip) ? "." + ip.split(".")[3] : ip || "");

function dgServiciosDe(id) {
  return (ESTADO.servicios || []).flatMap((g) => g.servicios || []).filter((s) => s.host === id);
}
function dgFilaServicio(s) {
  const ok = s.estado ? (s.estado.ok ? "ok" : "critico") : "";
  const dir = s.dns || (s.url || "").replace(/^https?:\/\//, "");
  return `<div class="dg-svc"><span class="dg-lamp ${ok}"></span><b>${esc(s.nombre)}</b><span class="dg-url">${esc(dir)}</span></div>`;
}
function dgEtiquetaRed(ip) {
  const r = dgRedDe(ip, ESTADO.redes);
  if (!r) return "";
  const c = dgColorRed(r, ESTADO.redes);
  return `<span class="dg-pill" style="--c:${c}">${r.vlan ? "VLAN " + r.vlan + " · " : ""}${esc(r.nombre)}</span>`;
}

function dgTarjeta(n, cuerpo, extra = "") {
  const sub = [n.modelo || n.ilo_datos?.modelo || "", ""].filter(Boolean)[0] || "";
  const so = n.so || n.reporte?.so || "";
  return `<div class="dg-disp s-${n.salud || "ok"} ${extra}" data-id="${esc(n.id)}">
    <div class="dg-pest"><span class="dg-punto"></span><b>${esc(n.nombre)}</b><span>· ${esc(DG_TIPO[n.tipo] || n.tipo)}</span></div>
    <div class="dg-cuerpo">
      <div class="dg-cab">${dgIco(n.tipo, "dg-logo")}<div class="dg-datos">
        ${sub ? `<div class="dg-modelo">${esc(sub)}</div>` : ""}
        ${n.ip ? `<div class="dg-ip">${esc(n.ip)}${n.dns ? ` · <span>${esc(n.dns)}</span>` : ""}</div>` : ""}
        ${so ? `<div class="dg-so">${esc(so)}</div>` : ""}
      </div></div>
      ${cuerpo}
    </div></div>`;
}

function dgHardware(n) {
  const r = n.reporte || {}, ilo = n.ilo_datos || {}, t = [];
  const tile = (ico, k, v, s) => `<div class="dg-hw">${dgIco(ico, "dg-hw-ico")}<div><div class="k">${k}</div><div class="v">${esc(v)}</div>${s ? `<div class="s">${esc(s)}</div>` : ""}</div></div>`;
  const cpu = (r.cpu_modelo || ilo.cpu || "").replace(/\(R\)|\(TM\)|CPU|Intel/g, "").replace(/\s+/g, " ").trim();
  if (cpu) t.push(tile("cpu", "CPU", cpu, [ilo.cpus > 1 ? `${ilo.cpus} sockets` : "", r.nucleos ? `${r.nucleos} hilos` : "", r.cpu != null ? `uso ${Math.round(r.cpu)} %` : ""].filter(Boolean).join(" · ")));
  const ram = r.memoria?.total || (ilo.ram_gb ? ilo.ram_gb * 1e9 : 0);
  if (ram) t.push(tile("ram", "MEMORIA", `${Math.round(ram / 1024 ** 3)} GB`, r.memoria ? `${Math.round((100 * r.memoria.usada) / r.memoria.total)} % en uso` : ""));
  const nics = (r.red || []).filter((i) => /^(nic|en|eth|eno)/.test(i.nombre || ""));
  if (nics.length) t.push(tile("nic", "RED", `${nics.length}× ${dgVel(nics[0].velocidad) || "?"}`, nics.map((i) => i.nombre).join(" · ")));
  if (ilo.watts != null) t.push(tile("plug", "CONSUMO", `${ilo.watts} W`, ilo.firmware || ""));
  const alm = r.proxmox?.almacenamiento || [];
  const pool = alm.length ? `<div class="dg-pool"><div class="dg-pool-t">${dgIco("pool", "dg-hw-ico")}Almacenamiento</div>${alm.map((a) => {
    const p = a.total ? Math.round((100 * a.usado) / a.total) : 0;
    return `<div class="dg-vol"><span>${esc(a.nombre)}</span><span class="dg-barra ${p >= 85 ? "alto" : ""}"><i style="width:${p}%"></i></span><span>${dgBytes(a.total)}</span></div>`;
  }).join("")}</div>` : "";
  return t.length || pool ? `<div class="dg-col-hw"><div class="dg-sec">HARDWARE</div>${t.join("")}${pool}</div>` : "";
}

function dgInvitado(g) {
  const vm = g.vm || {}, svc = dgServiciosDe(g.id);
  const id = vm.vmid ? `${g.tipo === "lxc" ? "CT" : "VM"} ${vm.vmid}` : "";
  const rec = [vm.vcpus ? `${vm.vcpus} vCPU` : "", vm.mem_total ? `${(vm.mem_total / 1024 ** 3).toFixed(vm.mem_total < 4 * 1024 ** 3 ? 1 : 0)} GB` : ""].filter(Boolean).join(" · ");
  return `<div class="dg-inv s-${g.salud || "ok"}" data-id="${esc(g.id)}">
    <div class="dg-inv-cab">${dgIco(g.tipo, "dg-inv-ico")}<div class="dg-inv-txt"><b>${esc(g.nombre)}</b><div class="dg-ip">${esc(g.ip || "")}</div></div>
      <div class="dg-inv-id">${esc(id)}<br>${esc(dgCorta(g.ip))}</div></div>
    ${rec || g.so ? `<div class="dg-inv-sub">${esc([g.so, rec].filter(Boolean).join(" · "))}</div>` : ""}
    ${svc.map(dgFilaServicio).join("")}
  </div>`;
}

function dgHipervisor(h, invitados) {
  // grupos: por vswitch (redes internas) o por tipo
  const grupos = new Map();
  for (const g of invitados.sort((a, b) => (a.vm?.vmid || 0) - (b.vm?.vmid || 0) || a.nombre.localeCompare(b.nombre))) {
    const p = ESTADO.nodos.find((x) => x.id === g.padre);
    const clave = p?.tipo === "vswitch" ? p.nombre : g.tipo === "lxc" ? "Contenedores LXC" : g.tipo === "vm" ? "Máquinas virtuales" : "Otros";
    if (!grupos.has(clave)) grupos.set(clave, { red: p?.tipo === "vswitch" ? g.ip : null, items: [] });
    grupos.get(clave).items.push(g);
  }
  const bloques = [...grupos].map(([nombre, gr]) => `<div class="dg-grupo">
      <div class="dg-grupo-cab"><span>${esc(nombre)}</span><span>${gr.items.length}</span>${gr.red ? dgEtiquetaRed(gr.red) : ""}</div>
      <div class="dg-grupo-items">${gr.items.map(dgInvitado).join("")}</div></div>`).join("");
  const svc = dgServiciosDe(h.id);
  return dgTarjeta(h, `<div class="dg-hv">${dgHardware(h)}<div class="dg-col-inv">
      ${svc.length ? `<div class="dg-sec">SERVICIOS</div><div class="dg-svcs">${svc.map(dgFilaServicio).join("")}</div>` : ""}
      <div class="dg-sec">LXC Y VMS · ${invitados.length}</div>${bloques}</div></div>`, "dg-grande");
}

function dgClientes(lista) {
  if (!lista?.length) return "";
  return `<div class="dg-sec">CLIENTES</div><div class="dg-clientes">${lista.map((c) =>
    `<div class="dg-cli s-${c.salud || "ok"}" data-id="${esc(c.id)}"><span class="dg-lamp ${c.salud || "ok"}"></span>${esc(c.nombre)}<span class="dg-ip">${esc(dgCorta(c.ip))}</span></div>`).join("")}</div>`;
}

function dgSwitch(sw, puertos) {
  const nombre = (id) => ESTADO.nodos.find((n) => n.id === id)?.nombre || id;
  let previoSfp = false;
  const jacks = puertos.map((p) => {
    const sep = p.sfp && !previoSfp ? " sep" : ""; previoSfp = p.sfp;
    const c = p.con[0], n = c && ESTADO.nodos.find((x) => x.id === c.id);
    const color = c?.subida ? "#d5dde6" : c?.clase === "vlan20" ? DG_COLOR_RED.lab2901 : n ? dgColorRed(dgRedDe(n.ip, ESTADO.redes) || ESTADO.redes?.[0], ESTADO.redes) : "";
    const etq = p.con.map((x) => nombre(x.id)).join(" + ") || p.alias || "";
    return `<div class="dg-jack${sep}${p.up ? " up" : ""}${p.admin === false ? " off" : ""}" data-puerto="${esc(p.nombre)}" title="${esc(p.nombre + (etq ? " · " + etq : "") + (p.up ? " · " + dgVel(p.velocidad) : " · sin enlace"))}"${color ? ` style="--c:${color}"` : ""}>
      <span class="num">${esc(p.sfp ? "SFP" + p.num : p.num)}</span><span class="boca"><i></i></span><span class="led"></span><span class="etq">${esc(etq)}</span></div>`;
  }).join("");
  const s = sw.snmp || {};
  const info = [s.cpu != null ? `CPU ${s.cpu} %` : "", s.poe ? `PoE ${s.poe.uso}/${s.poe.total} W` : "", `${puertos.filter((p) => p.up).length}/${puertos.length} puertos con enlace`].filter(Boolean).join(" · ");
  return dgTarjeta(sw, `<div class="dg-puertos">${jacks}</div><div class="dg-pie">${esc(info)}</div>`, "dg-switch");
}

function dgRouter(r, hijos) {
  const jacks = hijos.map((h) => `<div class="dg-jack up" data-puerto="${esc(h.id)}" style="--c:${h.tipo === "wifi" ? "#e3b341" : h.tipo === "switch" ? "#d5dde6" : "#58a6ff"}">
      <span class="num">${esc(h.tipo === "wifi" ? "Wi-Fi" : "LAN")}</span><span class="boca"><i></i></span><span class="led"></span><span class="etq">${esc(h.nombre)}</span></div>`).join("");
  return dgTarjeta(r, `<div class="dg-puertos">${jacks}</div>${r.enlace ? `<div class="dg-pie">WAN · ${esc(r.enlace)}</div>` : ""}`, "dg-router");
}

function dgLeyenda() {
  const redes = (ESTADO.redes || []).map((r) => `<div class="dg-red" style="--c:${dgColorRed(r, ESTADO.redes)}">
      <div class="dg-red-cab"><b>${r.vlan ? "VLAN " + r.vlan : "—"}</b><span>${esc(r.nombre)}</span><code>${esc(r.cidr)}</code></div>
      <div class="dg-red-sub">${esc(r.uso || r.acceso || "")}</div></div>`).join("");
  const linea = (svg, t) => `<div class="dg-ley"><svg width="44" height="12">${svg}</svg><span>${t}</span></div>`;
  return `<div class="dg-lateral">
    <div class="dg-titulo"><h2>Homelab</h2><p>nd2tech · en vivo</p></div>
    <div class="dg-caja"><h3>Redes</h3>${redes}</div>
    <div class="dg-caja"><h3>Leyenda</h3>
      ${linea('<line x1="2" y1="6" x2="42" y2="6" stroke="#3a475a" stroke-width="7"/><line x1="2" y1="6" x2="42" y2="6" stroke="#d5dde6" stroke-width="3.5"/>', "troncal (subida del switch)")}
      ${linea('<line x1="2" y1="6" x2="42" y2="6" stroke="#58a6ff" stroke-width="2.4"/>', "cable, coloreado por red")}
      ${linea('<line x1="2" y1="6" x2="42" y2="6" stroke="#bc8cff" stroke-width="2.4"/>', "cable en VLAN 20 (lab 2901)")}
      ${linea('<line x1="2" y1="6" x2="42" y2="6" stroke="#e3b341" stroke-width="2" stroke-dasharray="5 4"/>', "Wi-Fi")}
      ${linea('<line x1="2" y1="6" x2="42" y2="6" stroke="#39c5cf" stroke-width="2" stroke-dasharray="2 4"/>', "túnel (WireGuard) o por Internet")}
      ${linea('<line x1="2" y1="6" x2="42" y2="6" stroke="#f85149" stroke-width="2.4"/>', "enlace caído")}
      <div class="dg-ley"><span class="dg-ejemplo-g"><i style="height:1.4px"></i><i style="height:2.4px"></i><i style="height:9.5px"></i></span><span>grosor = velocidad (100M · 1G · 10G)</span></div>
      <div class="dg-ley"><span class="dg-lamp ok"></span><span class="dg-lamp aviso"></span><span class="dg-lamp critico"></span><span>estado: bien · aviso · crítico</span></div>
      <div class="dg-ley"><span class="dg-jack up mini" style="--c:#58a6ff"><span class="boca"><i></i></span><span class="led"></span></span><span>puerto con enlace (LED verde)</span></div>
    </div>
    <p class="dg-credito">Diseño basado en homelab-diagram (MIT)</p>
  </div>`;
}

// ---------- cables ----------
const dgCaja = (el, base, k) => { const r = el.getBoundingClientRect(); return { x: (r.left - base.left) / k, y: (r.top - base.top) / k, w: r.width / k, h: r.height / k }; };
function dgRuta(x1, y1, x2, y2, carril) {
  if (Math.abs(x1 - x2) < 1) return `M${x1},${y1} V${y2}`;
  const r = Math.max(0, Math.min(8, Math.abs(x2 - x1) / 2, Math.abs(carril - y1), Math.abs(y2 - carril)));
  const s = x2 > x1 ? 1 : -1, v1 = carril > y1 ? 1 : -1, v2 = y2 > carril ? 1 : -1;
  return `M${x1},${y1} V${carril - v1 * r} Q${x1},${carril} ${x1 + s * r},${carril} H${x2 - s * r} Q${x2},${carril} ${x2},${carril + v2 * r} V${y2}`;
}

function dgCables(lienzo, svg, k) {
  const base = lienzo.getBoundingClientRect(), trazos = [];
  const tarj = (id) => lienzo.querySelector(`.dg-disp[data-id="${CSS.escape(id)}"]`) || lienzo.querySelector(`[data-id="${CSS.escape(id)}"]`);
  const porId = Object.fromEntries(ESTADO.nodos.map((n) => [n.id, n]));
  const llegadas = {};   // reparte los cables que llegan a la misma tarjeta
  const destinos = [];
  const add = (desdeEl, desdeX, haciaId, estilo) => {
    const d = tarj(haciaId); if (!d || !desdeEl) return;
    destinos.push({ desdeEl, desdeX, d, haciaId, estilo });
  };
  // puertos (switch y routers) → tarjeta destino
  lienzo.querySelectorAll(".dg-disp").forEach((t) => {
    const n = porId[t.dataset.id]; if (!n) return;
    t.querySelectorAll(".dg-jack[data-puerto]").forEach((j) => {
      const con = n.tipo === "switch" ? (DG_PUERTOS[n.id] || []).find((p) => p.nombre === j.dataset.puerto)?.con || [] : [{ id: j.dataset.puerto }];
      for (const c of con) {
        if (c.subida) continue;   // la subida se pinta desde el router
        const h = porId[c.id] || {};
        const caido = h.salud === "critico" && !h.apagable;
        const color = caido ? "#f85149" : h.tipo === "wifi" ? "#e3b341" : c.clase === "vlan20" ? DG_COLOR_RED.lab2901 : h.tipo === "switch" ? "#d5dde6" : dgColorRed(dgRedDe(h.ip, ESTADO.redes) || ESTADO.redes?.[0], ESTADO.redes);
        add(j, null, c.id, { color, ancho: h.tipo === "switch" ? 3.5 : dgGrosor(c.vel || h.enlace_vel), troncal: h.tipo === "switch", discontinuo: h.tipo === "wifi" ? "6 5" : "", etq: c.extra ? (c.etiqueta || "").split("·")[0].trim() : dgVel(c.vel || h.enlace_vel) });
      }
    });
  });
  // Internet → routers y externos
  const nube = lienzo.querySelector(".dg-nube");
  ESTADO.nodos.filter((n) => porId[n.padre]?.tipo === "internet").forEach((n) => add(nube, null, n.id, { color: "#8d9aab", ancho: 1.6, discontinuo: "2 4", etq: n.enlace || "" }));
  // enlaces extra no físicos (WireGuard, Wi-Fi de reserva): por el carril de la derecha
  const extras = (ESTADO.enlaces || []).filter((e) => e.tipo !== "fisico");

  for (const t of destinos) {
    const a = dgCaja(t.desdeEl, base, k), b = dgCaja(t.d, base, k);
    const x1 = t.desdeX ?? a.x + a.w / 2, y1 = t.desdeEl.classList.contains("dg-jack") ? dgCaja(t.desdeEl.closest(".dg-disp"), base, k).y + dgCaja(t.desdeEl.closest(".dg-disp"), base, k).h : a.y + a.h;
    const l = (llegadas[t.haciaId] ||= []); l.push(t);
    t.x1 = x1; t.y1 = y1; t.b = b;
  }
  // reparte las llegadas en la parte de arriba (o de abajo, si el destino está en la misma fila) de cada tarjeta
  for (const l of Object.values(llegadas)) {
    l.sort((p, q) => p.x1 - q.x1);
    l.forEach((t, i) => {
      t.abajo = t.b.y < t.y1 - 4;
      t.x2 = l.length === 1 ? t.b.x + Math.min(t.b.w / 2, 70) : t.b.x + 30 + Math.min(i * 42, t.b.w - 50);
      t.y2 = t.abajo ? t.b.y + t.b.h : t.b.y;
    });
  }
  // carriles: por cada origen, los cables más cortos van más arriba
  const porOrigen = {};
  destinos.forEach((t) => (porOrigen[Math.round(t.y1)] ||= []).push(t));
  for (const grupo of Object.values(porOrigen)) {
    const normales = grupo.filter((t) => !t.abajo), bajo = grupo.filter((t) => t.abajo);
    normales.sort((p, q) => Math.abs(p.x2 - p.x1) - Math.abs(q.x2 - q.x1));
    if (normales.length) {
      const hueco = Math.max(12, Math.min(...normales.map((t) => t.y2)) - normales[0].y1 - 14);
      normales.forEach((t, i) => { t.carril = t.y1 + 10 + (i * hueco) / normales.length; });
    }
    bajo.forEach((t, i) => { t.carril = Math.max(t.y1, t.y2) + 16 + i * 8; });
  }
  for (const t of destinos) {
    const e = t.estilo;
    let d;
    if (t.abajo && !t.desdeEl.classList.contains("dg-jack")) {
      const a = dgCaja(t.desdeEl, base, k), der = t.b.x > a.x, ym = Math.max(t.b.y + 20, Math.min(t.b.y + t.b.h - 10, a.y + a.h / 2));
      t.x2 = der ? t.b.x : t.b.x + t.b.w; t.y2 = ym;
      d = `M${der ? a.x + a.w : a.x},${ym} H${t.x2}`;
    } else d = dgRuta(t.x1, t.y1, t.x2, t.y2, t.carril);
    if (e.troncal) trazos.push(`<path d="${d}" class="dg-cable" stroke="#3a475a" stroke-width="${e.ancho + 3.4}"/>`);
    trazos.push(`<path d="${d}" class="dg-cable" stroke="${e.color}" stroke-width="${e.ancho}"${e.discontinuo ? ` stroke-dasharray="${e.discontinuo}"` : ""}/>`);
    trazos.push(`<circle cx="${t.x2}" cy="${t.y2}" r="3" fill="${e.color}"/>`);
    if (e.etq) trazos.push(`<text class="dg-cable-etq" x="${t.x2 + 6}" y="${t.y2 - 6}">${esc(e.etq)}</text>`);
  }
  // extras: salen por la derecha del origen, bajan por un carril a la derecha de todo y entran por encima del destino
  const ancho = lienzo.scrollWidth / 1;
  extras.forEach((e, i) => {
    const A = tarj(e.a), B = tarj(e.b); if (!A || !B) return;
    let a = dgCaja(A, base, k), b = dgCaja(B, base, k);
    if (a.y > b.y) [a, b] = [b, a];
    const xl = Math.max(a.x + a.w, b.x + b.w) + 30 + i * 14;
    const y1 = a.y + Math.min(40, a.h / 2) + i * 8, ys = b.y - 5 - i * 4, x2 = b.x + b.w - 20 - i * 10;
    const col = /wireguard|vpn|túnel/i.test(e.etiqueta || "") ? "#39c5cf" : "#e3b341";
    trazos.push(`<path class="dg-cable" d="M${a.x + a.w},${y1} H${xl} V${ys} H${x2} V${b.y}" stroke="${col}" stroke-width="2" stroke-dasharray="${col === "#39c5cf" ? "2 4" : "6 5"}"/>`);
    trazos.push(`<text class="dg-cable-etq" x="${xl + 6}" y="${(y1 + ys) / 2}">${esc(e.etiqueta || "")}</text>`);
  });
  svg.setAttribute("width", Math.max(ancho, lienzo.scrollWidth) + 400);
  svg.setAttribute("height", lienzo.scrollHeight + 40);
  svg.innerHTML = trazos.join("");
}

// ---------- vista ----------
let DG_PUERTOS = {};
let DG = { k: 0.6, x: 20, y: 20 }, dgPrimeraVez = !localStorage.getItem("dg.vista");
try { Object.assign(DG, JSON.parse(localStorage.getItem("dg.vista") || "{}")); } catch { /* sin almacenamiento */ }
const dgGuardar = () => { try { localStorage.setItem("dg.vista", JSON.stringify(DG)); } catch { /* nada */ } };
const dgAplicar = () => {
  const l = document.getElementById("dg-lienzo"); if (!l) return;
  l.style.transform = `translate(${DG.x}px,${DG.y}px) scale(${DG.k})`;
  const z = document.getElementById("dg-zoom-nivel"); if (z) z.textContent = Math.round(DG.k * 100) + "%";
};

function pintarDiagrama() {
  if (typeof vistaActual !== "function" || vistaActual() !== "diagrama" || !ESTADO) return;
  const raiz = document.getElementById("diagrama"); if (!raiz) return;
  const M = dgModelo(ESTADO);
  DG_PUERTOS = Object.fromEntries(M.switches.map((s) => [s.id, dgPuertosSwitch(s, ESTADO.nodos, ESTADO.enlaces)]));
  // orden de las tarjetas de acceso según el puerto del switch, para que los cables apenas se crucen
  const ordenPuerto = (n) => { for (const s of M.switches) { const i = (DG_PUERTOS[s.id] || []).findIndex((p) => p.con.some((c) => c.id === n.id)); if (i >= 0) return i; } return 99; };
  const acceso = [...M.acceso].sort((a, b) => ordenPuerto(a) - ordenPuerto(b));
  const hijosDe = (id) => ESTADO.nodos.filter((n) => n.padre === id && n.tipo !== "vswitch");
  const html = `${dgLeyenda()}
    <div class="dg-principal">
      <div class="dg-fila">${M.nube ? `<div class="dg-nube" data-id="${esc(M.nube.id)}"><svg viewBox="0 0 220 110"><path d="M52 96h120a34 34 0 0 0 2-68 46 46 0 0 0-86-8 34 34 0 0 0-36 76z"/></svg><b>Internet</b><span>${esc(M.routers[0]?.enlace || "")}</span></div>` : ""}
        ${M.externos.map((n) => dgTarjeta(n, `${dgServiciosDe(n.id).map(dgFilaServicio).join("")}`)).join("")}</div>
      <div class="dg-fila">${M.routers.map((r) => dgRouter(r, hijosDe(r.id))).join("")}</div>
      <div class="dg-fila">${M.switches.map((s) => dgSwitch(s, DG_PUERTOS[s.id])).join("")}
        ${M.segunda.map((n) => dgTarjeta(n, dgClientes(M.clientes[n.id]), n.tipo === "wifi" ? "dg-wifi" : "")).join("")}</div>
      <div class="dg-fila dg-abajo">
        ${acceso.map((n) => dgTarjeta(n, dgClientes(M.clientes[n.id]))).join("")}
        ${M.hipervisores.length ? `<div class="dg-zona"><div class="dg-zona-t"><b>Servidores</b><span>hipervisores con sus LXC y VMs</span></div>
          <div class="dg-zona-c">${M.hipervisores.map((h) => dgHipervisor(h, M.invitados[h.id] || [])).join("")}</div></div>` : ""}
      </div>
      ${M.sueltos.length ? `<div class="dg-fila">${M.sueltos.map((n) => dgTarjeta(n, "")).join("")}</div>` : ""}
    </div>`;
  let l = document.getElementById("dg-lienzo");
  if (!l) {
    raiz.innerHTML = `<div id="dg-lienzo"><svg id="dg-cables"></svg><div id="dg-contenido"></div></div>`;
    l = document.getElementById("dg-lienzo");
    dgEventos(raiz);
  }
  const cont = document.getElementById("dg-contenido");
  if (cont._html !== html) { cont.innerHTML = html; cont._html = html; }
  dgAplicar();
  dgCables(cont, document.getElementById("dg-cables"), DG.k);
  if (dgPrimeraVez && raiz.clientWidth) { dgPrimeraVez = false; dgAjustar(); }
}

let dgArrastre = null, dgMovido = false;
function dgEventos(raiz) {
  raiz.addEventListener("wheel", (e) => {
    e.preventDefault();
    const r = raiz.getBoundingClientRect(), px = e.clientX - r.left, py = e.clientY - r.top;
    const k2 = Math.min(2.5, Math.max(0.15, DG.k * (e.deltaY < 0 ? 1.12 : 1 / 1.12)));
    DG.x = px - ((px - DG.x) * k2) / DG.k; DG.y = py - ((py - DG.y) * k2) / DG.k; DG.k = k2;
    dgAplicar(); dgGuardar();
  }, { passive: false });
  raiz.addEventListener("pointerdown", (e) => { if (e.button !== 0) return; dgArrastre = { x: e.clientX - DG.x, y: e.clientY - DG.y, x0: e.clientX, y0: e.clientY }; dgMovido = false; });
  window.addEventListener("pointermove", (e) => {
    if (!dgArrastre) return;
    if (Math.abs(e.clientX - dgArrastre.x0) + Math.abs(e.clientY - dgArrastre.y0) > 4) { dgMovido = true; raiz.classList.add("moviendo"); }
    if (dgMovido) { DG.x = e.clientX - dgArrastre.x; DG.y = e.clientY - dgArrastre.y; dgAplicar(); }
  });
  window.addEventListener("pointerup", () => { if (dgArrastre && dgMovido) dgGuardar(); dgArrastre = null; raiz.classList.remove("moviendo"); });
  raiz.addEventListener("click", (e) => {
    if (dgMovido) return;
    const t = e.target.closest("[data-id]");
    if (t && ESTADO.nodos.some((n) => n.id === t.dataset.id)) { e.stopPropagation(); abrir(t.dataset.id, t); }
  });
}
function dgAjustar() {
  const raiz = document.getElementById("diagrama"), c = document.getElementById("dg-contenido"); if (!raiz || !c) return;
  const W = c.scrollWidth + 300, H = c.scrollHeight + 40;
  DG.k = Math.max(0.15, Math.min(1.2, Math.min(raiz.clientWidth / W, raiz.clientHeight / H)));
  DG.x = (raiz.clientWidth - W * DG.k) / 2; DG.y = 10;
  dgAplicar(); dgGuardar(); pintarDiagrama();
}
document.getElementById("dg-mas")?.addEventListener("click", () => { DG.k = Math.min(2.5, DG.k * 1.2); dgAplicar(); dgGuardar(); pintarDiagrama(); });
document.getElementById("dg-menos")?.addEventListener("click", () => { DG.k = Math.max(0.15, DG.k / 1.2); dgAplicar(); dgGuardar(); pintarDiagrama(); });
document.getElementById("dg-ajustar")?.addEventListener("click", dgAjustar);

// se pinta en cada refresco (tras la topología) y al entrar en la pestaña
if (typeof pintarTopologia === "function") {
  const _pt = pintarTopologia;
  pintarTopologia = function () { _pt(); try { pintarDiagrama(); } catch (e) { console.error("Diagrama:", e); } };
}
window.addEventListener("hashchange", () => requestAnimationFrame(() => { try { pintarDiagrama(); } catch (e) { console.error("Diagrama:", e); } }));
