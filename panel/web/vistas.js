// Vistas en árbol y tarjetas: Equipos (físico → LXC/VM/contenedores → servicios), Red, Accesos y Alertas.
// Se carga después de app.js y sustituye a sus funciones de pintado con el mismo nombre; app.js no cambia.

// ---------- Equipos: árbol por equipo físico ----------
const ABIERTOS = new Set();
try { JSON.parse(localStorage.getItem("eq.abiertos") || "[]").forEach((k) => ABIERTOS.add(k)); } catch { /* sin almacenamiento */ }
function guardarAbiertos() { try { localStorage.setItem("eq.abiertos", JSON.stringify([...ABIERTOS])); } catch { /* sin almacenamiento */ } }

const FISICOS = ["hipervisor", "servidor", "pc", "externo"];
const ORDEN_FISICO = { hipervisor: 0, servidor: 1, pc: 2, externo: 3 };

// Sube por "padre" (saltando vswitches y el ESXi) hasta el hipervisor físico que aloja al equipo.
function hospedador(n, porId) {
  const visto = new Set();
  let p = porId[n.padre];
  while (p && !visto.has(p.id)) {
    visto.add(p.id);
    if (p.tipo === "hipervisor") return p;
    p = porId[p.padre];
  }
  return null;
}

function estructuraEquipos() {
  const nodos = ESTADO.nodos, porId = Object.fromEntries(nodos.map((n) => [n.id, n]));
  const alojado = (n) => ["vm", "lxc"].includes(n.tipo);
  const hijosDe = {}, sueltos = [];
  for (const n of nodos.filter(alojado)) {
    const h = hospedador(n, porId);
    if (h) (hijosDe[h.id] ||= []).push(n); else sueltos.push(n);
  }
  // un "servidor" colgado de un hipervisor (el ESXi del DL380) es una capa del mismo equipo: sus servicios se cuentan en él
  const capas = {};
  for (const n of nodos.filter((x) => x.tipo === "servidor")) {
    const h = hospedador(n, porId);
    if (h) (capas[h.id] ||= []).push(n.id);
  }
  const raices = nodos.filter((n) => FISICOS.includes(n.tipo) && !hospedador(n, porId))
    .sort((a, b) => ORDEN_FISICO[a.tipo] - ORDEN_FISICO[b.tipo] || a.nombre.localeCompare(b.nombre));
  const otros = nodos.filter((n) => !VIRT.has(n.tipo) && !alojado(n) && !raices.includes(n) && !(n.tipo === "servidor"))
    .sort((a, b) => a.nombre.localeCompare(b.nombre));
  return { raices, hijosDe, sueltos, capas, otros };
}

function serviciosDe(ids) {
  return (ESTADO.servicios || []).flatMap((g) => g.servicios).filter((s) => ids.includes(s.host));
}
function filaServicio(s) {
  const [sal, texto] = saludServicio(s), e = s.estado;
  const detalle = e?.ok ? `${e.ms} ms` : e?.error ? esc(e.error) : "";
  const nombre = s.url ? `<a href="${esc(s.url)}" target="_blank" rel="noopener">${esc(s.nombre)} ↗</a>` : esc(s.nombre);
  return `<div class="eq-svc ${sal}"><span class="punto" style="background:${COLOR[sal]}"></span><span class="eq-svc-n">${nombre}</span>
    <span class="eq-svc-d">${esc(s.desc || "")}</span><span class="ins ${sal === "ok" ? "ok" : sal === "critico" ? "critico" : ""}">${texto}${detalle ? " · " + detalle : ""}</span></div>`;
}
function filaDocker(c) {
  const sal = saludDocker(c);
  const p = c.puertos.length ? c.puertos : PUERTOS_RED_HOST[c.nombre] || [];
  return `<div class="eq-svc ${sal}"><span class="punto" style="background:${COLOR[sal]}"></span><span class="eq-svc-n">${icono("docker")}${esc(c.nombre)}</span>
    <span class="eq-svc-d">${p.length ? "puerto " + esc(p.join(", ")) : "sin puerto publicado"}</span><span class="ins ${sal === "ok" ? "ok" : sal === "critico" ? "critico" : ""}">${sal === "ok" ? "En marcha" : sal === "apagado" ? "Parado" : NOMBRE_SALUD[sal]}</span></div>`;
}
function listaServicios(n, ids) {
  const sv = serviciosDe(ids), dk = (n.reporte?.docker || []).slice().sort((a, b) => a.nombre.localeCompare(b.nombre));
  if (!sv.length && !dk.length) return '<div class="eq-vacio">Sin servicios configurados</div>';
  return sv.map(filaServicio).join("") + dk.map(filaDocker).join("");
}

function resumenNodo(n, hijos, ids) {
  const sv = serviciosDe(ids).length + (n.reporte?.docker?.length || 0);
  const partes = [];
  if (hijos?.length) partes.push(`${hijos.length} ${hijos.every((h) => h.tipo === "lxc") ? "LXC" : hijos.every((h) => h.tipo === "vm") ? "VMs" : "VMs y LXC"}`);
  if (sv) partes.push(`${sv} servicio${sv === 1 ? "" : "s"}`);
  const al = n.alertas.filter((a) => a.nivel !== "info").length;
  if (al) partes.push(`<span class="ins ${n.salud === "critico" ? "critico" : "aviso"}">${al} alerta${al === 1 ? "" : "s"}</span>`);
  return partes.map((p) => (p.startsWith("<") ? p : `<span class="ins">${p}</span>`)).join("");
}

function cabeceraNodo(n, { abierto, hay, hijos, ids, nivel }) {
  const m = metricas(n);
  const sub = [subtitulo(n), n.reporte?.so || n.so || n.fabricante || n.modelo].filter(Boolean).join(" · ");
  return `<div class="eq-cab" role="button" tabindex="0" aria-expanded="${abierto}" data-toggle="${esc(n.id)}" data-nivel="${nivel}">
    <span class="eq-flecha${hay ? "" : " vacio"}">▸</span>${icono(n.tipo)}
    <div class="eq-id"><div class="t-nombre">${esc(n.nombre)}</div><div class="t-sub">${esc(sub)}</div></div>
    <div class="eq-ins">${resumenNodo(n, hijos, ids)}</div>
    ${m && n.online ? `<div class="eq-barras">${barra("CPU", m.cpu, n.id + ":cpu")}${barra("RAM", m.ram, n.id + ":ram")}</div>` : '<div class="eq-barras"></div>'}
    <span class="estado"><span class="punto" style="background:${COLOR[n.salud]}"></span>${NOMBRE_SALUD[n.salud]}</span>
    <button class="eq-det" data-detalle="${esc(n.id)}" title="Ver el detalle completo">Detalle ›</button>
  </div>`;
}

function bloqueHijo(n) {
  const k = "h:" + n.id, abierto = ABIERTOS.has(k), docker = n.reporte?.docker?.length || 0;
  const hay = serviciosDe([n.id]).length + docker > 0;
  return `<div class="eq-nodo eq-hijo ${n.salud}" data-clave="${esc(k)}">
    ${cabeceraNodo(n, { abierto, hay, hijos: null, ids: [n.id], nivel: 2 }).replace('data-toggle="' + esc(n.id) + '"', 'data-toggle="' + esc(k) + '"')}
    <div class="eq-cuerpo"${abierto ? "" : " hidden"}>${listaServicios(n, [n.id])}</div>
  </div>`;
}

function bloqueRaiz(n, est) {
  const k = "r:" + n.id, abierto = ABIERTOS.has(k);
  const hijos = (est.hijosDe[n.id] || []).slice().sort((a, b) => a.nombre.localeCompare(b.nombre));
  const ids = [n.id, ...(est.capas[n.id] || [])];
  const hay = hijos.length + serviciosDe(ids).length + (n.reporte?.docker?.length || 0) > 0;
  const propios = serviciosDe(ids), dk = n.reporte?.docker || [];
  return `<div class="tarjeta eq-nodo eq-raiz ${n.salud}" data-clave="${esc(k)}">
    ${cabeceraNodo(n, { abierto, hay, hijos, ids, nivel: 1 }).replace('data-toggle="' + esc(n.id) + '"', 'data-toggle="' + esc(k) + '"')}
    <div class="eq-cuerpo"${abierto ? "" : " hidden"}>
      ${propios.length || dk.length ? `<div class="eq-grupo"><div class="eq-grupo-t">Servicios del equipo</div>${listaServicios(n, ids)}</div>` : ""}
      ${hijos.length ? `<div class="eq-grupo"><div class="eq-grupo-t">${hijos.some((h) => h.tipo === "vm") && hijos.some((h) => h.tipo === "lxc") ? "Máquinas virtuales y contenedores LXC" : hijos[0].tipo === "lxc" ? "Contenedores LXC" : "Máquinas virtuales"}</div>${hijos.map(bloqueHijo).join("")}</div>` : ""}
    </div>
  </div>`;
}

function bloqueOtros(lista) {
  const k = "otros", abierto = ABIERTOS.has(k);
  return `<div class="tarjeta eq-nodo eq-otros" data-clave="${k}">
    <div class="eq-cab" role="button" tabindex="0" aria-expanded="${abierto}" data-toggle="${k}" data-nivel="1">
      <span class="eq-flecha">▸</span>${icono("iot")}<div class="eq-id"><div class="t-nombre">Red, IoT y otros dispositivos</div><div class="t-sub">Routers, switches, extensores y equipos sueltos</div></div>
      <div class="eq-ins"><span class="ins">${lista.length} dispositivos</span></div><div class="eq-barras"></div><span></span><span></span>
    </div>
    <div class="eq-cuerpo"${abierto ? "" : " hidden"}><div class="eq-grupo">${lista.map((n) => `<div class="eq-fila" data-detalle="${esc(n.id)}">
      <span class="punto" style="background:${COLOR[n.salud]}"></span>${icono(n.tipo)}<span class="eq-svc-n">${esc(n.nombre)}</span>
      <span class="eq-svc-d">${esc(subtitulo(n))}</span><span class="ins ${n.salud === "ok" ? "ok" : n.salud === "critico" ? "critico" : ""}">${NOMBRE_SALUD[n.salud]}</span></div>`).join("")}</div></div>
  </div>`;
}

// Anillo de porcentaje (SVG): pista + arco con el color del nivel de uso
function anillo(etiqueta, v) {
  const ok = Number.isFinite(v), p = ok ? Math.max(0, Math.min(v, 100)) : 0, c = 2 * Math.PI * 30;
  return `<div class="eq-anillo${ok ? "" : " sin"}"><svg viewBox="0 0 80 80" aria-hidden="true"><circle class="pista" cx="40" cy="40" r="30"/>
    <circle class="arco ${ok ? nivelUso(v) || "ok" : ""}" cx="40" cy="40" r="30" stroke-dasharray="${(c * p / 100).toFixed(1)} ${c.toFixed(1)}" transform="rotate(-90 40 40)"/>
    <text x="40" y="45" text-anchor="middle">${ok ? Math.round(v) + "%" : "—"}</text></svg><span>${etiqueta}</span></div>`;
}
let SEL_EQ = null;
try { SEL_EQ = localStorage.getItem("eq.sel"); } catch { /* sin almacenamiento */ }

function ficha(n, est, sel) {
  const m = n.online ? metricas(n) : null, g = (n.reporte?.gpus || n.gpus || [])[0];
  const hijos = (est.hijosDe[n.id] || []).length, ids = [n.id, ...(est.capas[n.id] || [])];
  const sv = serviciosDe(ids).length + (n.reporte?.docker?.length || 0);
  return `<div class="tarjeta eq-ficha ${n.salud}${sel ? " sel" : ""}" role="button" tabindex="0" data-ficha="${esc(n.id)}" aria-pressed="${sel}">
    <div class="eq-ficha-cab">${icono(n.tipo)}<div class="eq-id"><div class="t-nombre">${esc(n.nombre)}</div><div class="t-sub">${esc(subtitulo(n))}</div></div>
      <span class="punto" style="background:${COLOR[n.salud]}" title="${NOMBRE_SALUD[n.salud]}"></span></div>
    <div class="eq-anillos">${anillo("CPU", m?.cpu)}${anillo("RAM", m?.ram)}${anillo("GPU", g?.util)}${anillo("Disco", m?.disco)}</div>
    <div class="eq-ficha-pie"><span>${hijos ? hijos + " LXC/VM" : "—"} · ${sv} serv.</span><span class="eq-mas">${sel ? "Info abierta ▾" : "Ver info ▸"}</span></div>
  </div>`;
}

let SEL_HIJO = null;
const clsOk = (sal) => (sal === "ok" ? "ok" : sal === "critico" ? "critico" : sal === "aviso" ? "aviso" : "");

// cuadro de un servicio (comprobación HTTP) o de un contenedor Docker
function cuadroServicio(s) {
  const [sal, texto] = saludServicio(s), e = s.estado;
  const detalle = e?.ok ? `${e.ms} ms` : e?.error ? esc(e.error) : "";
  const u = SVHIST?.uptime?.[s.id];
  const tag = s.url ? "a" : "div";
  return `<${tag} class="eq-cuadro ${sal}"${s.url ? ` href="${esc(s.url)}" target="_blank" rel="noopener"` : ""}>
    <div class="eq-cuadro-cab">${icono(s.icono || "servicio")}<span class="punto" style="background:${COLOR[sal]}"></span></div>
    <div class="eq-cuadro-n">${esc(s.nombre)}</div>
    <div class="eq-cuadro-d">${esc(s.desc || "")}</div>
    ${s.dns ? `<div class="sv-dns mono" title="Nombre interno (DNS del Pi-hole)">${esc(s.dns)}</div>` : ""}
    <div class="eq-cuadro-pie"><span class="ins ${clsOk(sal)}">${texto}</span>${detalle ? `<span class="ins">${detalle}</span>` : ""}${u?.h24 != null ? `<span class="ins" title="7 días: ${u.d7} %">24 h: ${u.h24.toFixed(u.h24 >= 99.95 ? 0 : 1)} %</span>` : ""}</div>
    ${s.url ? `<div class="eq-cuadro-url mono">${esc(s.url.replace(/^https?:\/\//, ""))} ↗</div>` : ""}
  </${tag}>`;
}
function cuadroDocker(c) {
  const sal = saludDocker(c), p = c.puertos.length ? c.puertos : PUERTOS_RED_HOST[c.nombre] || [];
  return `<div class="eq-cuadro ${sal}"><div class="eq-cuadro-cab">${icono("docker")}<span class="punto" style="background:${COLOR[sal]}"></span></div>
    <div class="eq-cuadro-n">${esc(c.nombre)}</div><div class="eq-cuadro-d">Contenedor Docker · ${p.length ? "puerto " + esc(p.join(", ")) : "sin puerto publicado"}</div>
    <div class="eq-cuadro-pie"><span class="ins ${clsOk(sal)}">${sal === "ok" ? "En marcha" : sal === "apagado" ? "Parado" : NOMBRE_SALUD[sal]}</span></div></div>`;
}
function cuadrosServicios(n, ids) {
  const sv = serviciosDe(ids), dk = (n.reporte?.docker || []).slice().sort((a, b) => a.nombre.localeCompare(b.nombre));
  return sv.map(cuadroServicio).join("") + dk.map(cuadroDocker).join("");
}
// cuadro de una VM o LXC: estado, IP, CPU/RAM y cuántos servicios tiene
function cuadroHijo(n, sel) {
  const m = n.online ? metricas(n) : null, sv = serviciosDe([n.id]).length + (n.reporte?.docker?.length || 0);
  return `<div class="eq-cuadro eq-hijo-c ${n.salud}${sel ? " sel" : ""}" role="button" tabindex="0" data-hijo="${esc(n.id)}" aria-pressed="${sel}">
    <div class="eq-cuadro-cab">${icono(n.tipo)}<span class="ins">${n.tipo === "lxc" ? "LXC" : "VM"}</span><span class="punto" style="background:${COLOR[n.salud]}" title="${NOMBRE_SALUD[n.salud]}"></span></div>
    <div class="eq-cuadro-n">${esc(n.nombre)}</div>
    <div class="eq-cuadro-d mono">${esc(subtitulo(n))}</div>
    ${m ? `<div class="barras">${barra("CPU", m.cpu)}${barra("RAM", m.ram)}</div>` : ""}
    <div class="eq-cuadro-pie"><span class="ins ${clsOk(n.salud)}">${NOMBRE_SALUD[n.salud]}</span><span class="ins">${sv} servicio${sv === 1 ? "" : "s"}</span></div>
  </div>`;
}

function panelEquipo(n, est) {
  const hijos = (est.hijosDe[n.id] || []).slice().sort((a, b) => a.nombre.localeCompare(b.nombre));
  const ids = [n.id, ...(est.capas[n.id] || [])];
  const propios = cuadrosServicios(n, ids);
  const hijo = hijos.find((h) => h.id === SEL_HIJO);
  const m = n.online ? metricas(n) : null;
  const titulo = hijos.some((h) => h.tipo === "vm") && hijos.some((h) => h.tipo === "lxc") ? "Máquinas virtuales y contenedores LXC" : hijos[0]?.tipo === "lxc" ? "Contenedores LXC" : "Máquinas virtuales";
  return `<div class="tarjeta eq-panel">
    <div class="eq-panel-t">${icono(n.tipo)}<div><h3>${esc(n.nombre)}</h3><div class="t-sub">${esc([subtitulo(n), n.reporte?.so || n.so || n.fabricante || n.modelo].filter(Boolean).join(" · "))}</div></div>
      <span class="estado"><span class="punto" style="background:${COLOR[n.salud]}"></span>${NOMBRE_SALUD[n.salud]}</span>
      <div class="insignias">${insignias(n)}</div>
      <button class="eq-det" data-detalle="${esc(n.id)}">Ver detalle técnico ›</button></div>
    ${propios ? `<div class="eq-grupo"><div class="eq-grupo-t">Servicios</div><div class="eq-cuadros">${propios}</div></div>` : ""}
    ${hijos.length ? `<div class="eq-grupo"><div class="eq-grupo-t">${titulo} · ${hijos.length}</div><div class="eq-cuadros">${hijos.map((h) => cuadroHijo(h, h.id === SEL_HIJO)).join("")}</div></div>` : ""}
    ${hijo ? `<div class="eq-subpanel"><div class="eq-panel-t">${icono(hijo.tipo)}<div><h3>${esc(hijo.nombre)}</h3><div class="t-sub">Servicios de esta ${hijo.tipo === "lxc" ? "LXC" : "máquina virtual"}</div></div>
        <button class="eq-det" data-detalle="${esc(hijo.id)}">Ver detalle técnico ›</button></div>
      ${cuadrosServicios(hijo, [hijo.id]) ? `<div class="eq-cuadros">${cuadrosServicios(hijo, [hijo.id])}</div>` : '<div class="eq-vacio">Sin servicios registrados en esta máquina.</div>'}</div>` : ""}
    ${!propios && !hijos.length ? '<div class="eq-vacio">Este equipo no tiene servicios, LXC ni VMs registrados.</div>' : ""}
  </div>`;
}

function pintarTarjetas() {
  const est = estructuraEquipos();
  if (!est.raices.some((n) => n.id === SEL_EQ)) { SEL_EQ = null; SEL_HIJO = null; }
  const n = est.raices.find((x) => x.id === SEL_EQ);
  $("#arbol").innerHTML = `<div class="eq-fichas">${est.raices.map((x) => ficha(x, est, x.id === SEL_EQ)).join("")}</div>
    ${n ? panelEquipo(n, est) : '<div class="eq-pista">Pulsa un equipo para ver sus servicios, LXC y máquinas virtuales.</div>'}
    <div class="eq-arbol">${est.sueltos.length ? bloqueRaiz({ id: "sin-asignar", nombre: "Sin equipo asignado", tipo: "desconocido", salud: "apagado", alertas: [], reporte: null, online: false }, { hijosDe: { "sin-asignar": est.sueltos }, capas: {} }) : ""}
    ${est.otros.length ? bloqueOtros(est.otros) : ""}</div>`;
  animarNumeros($("#arbol"));
}
window.pintarTarjetas = pintarTarjetas;
window.pintarDockers = function () {};

document.addEventListener("click", (e) => {
  const det = e.target.closest("[data-detalle]");
  if (det && det.closest("#arbol")) { e.stopPropagation(); abrir(det.dataset.detalle, det.closest(".eq-nodo") || det); return; }
  const hj = e.target.closest("#arbol [data-hijo]");
  if (hj && !e.target.closest("a")) { SEL_HIJO = SEL_HIJO === hj.dataset.hijo ? null : hj.dataset.hijo; pintarTarjetas(); document.querySelector("#arbol .eq-subpanel")?.scrollIntoView({ block: "nearest", behavior: "smooth" }); return; }
  const fi = e.target.closest("#arbol [data-ficha]");
  if (fi) { elegirFicha(fi.dataset.ficha); return; }
  const cab = e.target.closest("#arbol [data-toggle]");
  if (cab && !e.target.closest("a")) alternar(cab.dataset.toggle);
}, true);
document.addEventListener("keydown", (e) => {
  if (e.key !== "Enter" && e.key !== " ") return;
  if (e.target.matches?.("#arbol [data-toggle]")) { e.preventDefault(); alternar(e.target.dataset.toggle); }
  else if (e.target.matches?.("#arbol [data-ficha]")) { e.preventDefault(); elegirFicha(e.target.dataset.ficha); }
  else if (e.target.matches?.("#arbol [data-hijo]")) { e.preventDefault(); e.target.click(); }
});
function elegirFicha(id) {
  SEL_EQ = SEL_EQ === id ? null : id;
  SEL_HIJO = null;
  try { SEL_EQ ? localStorage.setItem("eq.sel", SEL_EQ) : localStorage.removeItem("eq.sel"); } catch { /* sin almacenamiento */ }
  pintarTarjetas();
  document.querySelector("#arbol .eq-panel")?.scrollIntoView({ block: "nearest", behavior: "smooth" });
}
function alternar(k) {
  const nodo = [...document.querySelectorAll("#arbol .eq-nodo")].find((x) => x.dataset.clave === k);
  if (!nodo) return;
  const cuerpo = nodo.querySelector(":scope > .eq-cuerpo"), cab = nodo.querySelector(":scope > .eq-cab");
  const abrir_ = cuerpo.hidden;
  cuerpo.hidden = !abrir_;
  cab.setAttribute("aria-expanded", abrir_);
  abrir_ ? ABIERTOS.add(k) : ABIERTOS.delete(k);
  guardarAbiertos();
}
function todos(abrir_) {
  document.querySelectorAll("#arbol .eq-nodo").forEach((nodo) => {
    const cuerpo = nodo.querySelector(":scope > .eq-cuerpo");
    if (!cuerpo || !nodo.querySelector(":scope > .eq-cab .eq-flecha:not(.vacio)")) return;
    cuerpo.hidden = !abrir_;
    nodo.querySelector(":scope > .eq-cab").setAttribute("aria-expanded", abrir_);
    abrir_ ? ABIERTOS.add(nodo.dataset.clave) : ABIERTOS.delete(nodo.dataset.clave);
  });
  guardarAbiertos();
}

// ---------- Inicio: el resto queda tras un botón ----------
$("#dash-mas-btn")?.addEventListener("click", (e) => {
  const caja = $("#dash-mas"), abre = caja.hidden;
  caja.hidden = !abre;
  e.currentTarget.setAttribute("aria-expanded", abre);
  e.currentTarget.textContent = abre ? "Ocultar detalle ▴" : "Ver más detalle ▾";
  if (abre && typeof PANORAMA !== "undefined" && PANORAMA) requestAnimationFrame(pintarGraficasInicio);
});

// ---------- Alertas en tarjetas ----------
function pintarAlertas() {
  const lista = agruparAlertas(ESTADO.nodos);
  const total = lista.reduce((s, g) => s + g.alertas.length, 0);
  $("#n-alertas").textContent = total ? `· ${total}` : "";
  const etiqueta = { critico: "Crítica", aviso: "Aviso", info: "Info" };
  $("#alertas").innerHTML = lista.length
    ? lista.map((g) => `<div class="tarjeta al-tarjeta ${g.nivel}" data-id="${esc(g.nodo.id)}" tabindex="0">
        <div class="t-cab">${icono(g.nodo.tipo)}<div style="min-width:0"><div class="t-nombre">${esc(g.nodo.nombre)}</div><div class="t-sub">${esc(subtitulo(g.nodo))}</div></div>
          <span class="estado"><span class="punto" style="background:${COLOR[g.nivel]}"></span>${g.alertas.length > 1 ? g.alertas.length + " alertas" : etiqueta[g.nivel] || g.nivel}</span></div>
        ${g.alertas.map((a) => `<div class="al-texto"><span class="punto" style="background:${COLOR[a.nivel]}"></span>${esc(a.texto)}</div>`).join("")}</div>`).join("")
    : '<div class="tarjeta al-vacio">✓ Todo en orden</div>';
  $("#alertas").querySelectorAll(".al-tarjeta").forEach((t) => t.addEventListener("click", () => abrir(t.dataset.id, t)));
  if (perfil.cliente && perfil.rol !== "lector") reconocerAlertas();
}
window.pintarAlertas = pintarAlertas;

// ---------- Accesos en tarjetas ----------
function pintarAccesos() {
  const porId = Object.fromEntries(ESTADO.nodos.map((n) => [n.id, n]));
  const red = (n) => {
    const p = porId[n.padre];
    if (!p) return "";
    if (p.tipo === "vswitch") return `${p.nombre.split(" · ")[1] || p.nombre} · ${p.red}`;
    return p.nombre + (n.enlace ? ` · ${n.enlace}` : "");
  };
  const grupos = {};
  for (const n of ESTADO.nodos.filter((n) => n.ssh)) (grupos[n.grupo || "Infraestructura"] ||= []).push(n);
  const dato = (k, v) => v ? `<div class="ac-dato"><span>${k}</span><b>${v}</b></div>` : "";
  $("#accesos").innerHTML = Object.entries(grupos).sort(([a], [b]) => (a === "Infraestructura" ? -1 : b === "Infraestructura" ? 1 : a.localeCompare(b)))
    .map(([g, lista]) => `<div class="cab-equipos ac-grupo"><h2>${esc(g)}</h2><span class="ayuda">${lista.length} equipos</span></div>
      <div class="ac-grid">${lista.sort((a, b) => a.nombre.localeCompare(b.nombre)).map((n) => {
        const ip = n.ip || n.reporte?.ips?.[0]?.ip?.split("/")[0] || "";
        return `<div class="tarjeta ac-tarjeta ${n.salud}">
          <div class="t-cab">${icono(n.tipo)}<div style="min-width:0"><div class="t-nombre"><a href="#" data-abrir="${esc(n.id)}">${esc(n.nombre)}</a></div>
            <div class="t-sub">${esc(n.reporte?.so || n.so || n.fabricante || "")}</div></div>
            <span class="estado"><span class="punto" style="background:${COLOR[n.salud]}"></span>${NOMBRE_SALUD[n.salud]}</span></div>
          ${dato("IP", ip ? `<code>${esc(ip)}</code>${n.ip_extra ? ` · <code>${esc(n.ip_extra)}</code>` : ""}` : "")}
          ${dato("Red", esc(red(n)))}
          <div class="ac-cmd"><code>${esc(n.ssh)}</code><button class="copiar" data-copiar="${esc(n.ssh)}">Copiar</button>${n.web ? `<a class="ac-web" href="${esc(n.web)}" target="_blank" rel="noopener">Web ↗</a>` : ""}</div>
          ${n.via ? `<div class="ayuda">${esc(n.via)}</div>` : ""}</div>`;
      }).join("")}</div>` + (g === "Infraestructura" ? comandosHost() : g === "Lab LPI" ? comandosLab() : "")).join("") +
    `<div class="nota">Los alias <code>ssh &lt;nombre&gt;</code> están en <code>~/.ssh/config</code> de <b>work</b>.</div>`;
  $("#accesos").querySelectorAll("[data-copiar]").forEach((b) => b.addEventListener("click", () => copiar(b.dataset.copiar, b)));
  $("#accesos").querySelectorAll("[data-abrir]").forEach((a) => a.addEventListener("click", (e) => { e.preventDefault(); abrir(a.dataset.abrir); }));
}
window.pintarAccesos = pintarAccesos;

// ---------- Red: conmutadores, clientes, tráfico e historial en tarjetas ----------
function tarjetaConmutador(n) {
  const sn = n.snmp, fis = sn?.puertos?.filter((p) => /^(Gi|Te|Fa)\d+\/\d+\/\d+$/.test(p.nombre) || /^(Gi|Fa)\d+\/\d+$/.test(p.nombre)) || [];
  const up = fis.filter((p) => p.up).length;
  const mini = (k, v) => `<div class="mini"><div class="k">${k}</div><div class="v">${v}</div></div>`;
  let cuerpo;
  if (sn && !sn.error && sn.puertos) {
    cuerpo = `<div class="minis">${[
      mini("Puertos activos", `${up}<small>/ ${fis.length}</small>`),
      sn.poe ? mini("PoE", `${sn.poe.uso ?? 0}<small> W</small>`) : "",
      sn.cpu != null ? mini("CPU", `${sn.cpu}<small>%</small>`) : "",
      sn.temps?.length ? mini("Temperatura", `${Math.max(...sn.temps)}<small> °C</small>`) : "",
      sn.uptime != null ? mini("Activo", `<small>${duracion(sn.uptime)}</small>`) : "",
    ].join("")}</div>
    <div class="puertos mini-puertos">${fis.map((p) => `<span class="p ${p.up ? "up" : ""} ${p.admin ? "" : "off"}" title="${esc(p.nombre)}${p.alias ? " · " + esc(p.alias) : ""}"></span>`).join("")}</div>`;
  } else cuerpo = `<div class="ayuda">${sn?.error ? "Sin datos SNMP: " + esc(sn.error) : "Sin datos SNMP"}</div>`;
  return `<div class="tarjeta rd-conmutador ${n.salud}" data-id="${esc(n.id)}">
    <div class="t-cab">${icono(n.tipo)}<div style="min-width:0"><div class="t-nombre">${esc(n.nombre)}</div><div class="t-sub">${esc([subtitulo(n), n.so || n.modelo].filter(Boolean).join(" · "))}</div></div>
      <span class="estado"><span class="punto" style="background:${COLOR[n.salud]}"></span>${NOMBRE_SALUD[n.salud]}</span></div>
    <div class="insignias">${insignias(n)}</div>${cuerpo}</div>`;
}

function pintarRed() {
  const cont = $("#red");
  if (!RED) { cont.innerHTML = '<div class="ayuda">Cargando…</div>'; return; }
  const macs = Object.fromEntries(ESTADO.nodos.filter((n) => n.mac).map((n) => [n.mac.toLowerCase(), n]));
  const ips = Object.fromEntries(ESTADO.nodos.filter((n) => n.ip && n.tipo !== "extensor").map((n) => [n.ip, n]));
  const ipDe = Object.fromEntries(RED.dispositivos.map((d) => [d.mac, d.ip]));
  const porMac = new Proxy({}, { get: (_, mac) => macs[mac] || ips[ipDe[mac]] });
  const ds = [...RED.dispositivos].sort((a, b) => b.online - a.online || b.ultima - a.ultima);
  const enLinea = ds.filter((d) => d.online).length;
  const conmut = ESTADO.nodos.filter((n) => ["switch", "router", "extensor"].includes(n.tipo) && !VIRT.has(n.tipo));
  const sw = ESTADO.nodos.find((n) => n.id === "cisco-3650")?.snmp;
  const trafico = (sw?.puertos || []).filter((p) => p.up && (p.rx || p.tx)).sort((a, b) => (b.rx + b.tx) - (a.rx + a.tx)).slice(0, 8);
  const tope = Math.max(1, ...trafico.map((p) => p.rx + p.tx));
  const nombreDe = (d) => { const n = porMac[d.mac]; return n ? esc(n.nombre) : d.nombre ? esc(d.nombre) : '<span class="ayuda">sin nombre</span>'; };

  cont.innerHTML = `
    <div class="cab-equipos rd-t"><h3>Conmutadores y router</h3><span class="ayuda">${conmut.length} equipos de red</span></div>
    <div class="rd-grid">${conmut.map(tarjetaConmutador).join("")}</div>

    <div class="cab-equipos rd-t"><h3>Clientes</h3><span class="chip"><b>${enLinea}</b> conectados ahora</span><span class="chip"><b>${ds.length}</b> vistos alguna vez</span>
      <span class="ayuda">Lo que ve el AP UniFi. ${RED.ts ? "Leído " + hace(RED.ts) : ""}</span></div>
    <div class="rd-grid rd-clientes">${ds.map((d) => `<div class="tarjeta rd-cliente ${d.online ? "ok" : "apagado"}">
      <div class="t-cab"><span class="punto-red ${d.online ? "ok" : "apagado"}"></span><div style="min-width:0"><div class="t-nombre">${nombreDe(d)}</div><div class="t-sub mono">${esc(d.ip || "—")}</div></div>
        <span class="estado">${d.online ? "Conectado" : "Desconectado"}</span></div>
      <div class="rd-datos"><span><em>MAC</em> <code>${esc(d.mac)}</code></span><span><em>Visto</em> ${d.online ? '<b class="ok-txt">ahora</b>' : fechaHora(d.ultima)}</span><span><em>Primera vez</em> ${fechaHora(d.primera)}</span></div>
      ${porMac[d.mac] && !porMac[d.mac].auto ? "" : '<span class="ins">no está en la topología</span>'}</div>`).join("") || '<div class="ayuda">Sin clientes registrados</div>'}</div>

    <div class="cab-equipos rd-t"><h3>Tráfico</h3><span class="ayuda">Puertos del Cisco 3650 con más actividad ahora</span></div>
    <div class="tarjeta rd-trafico">${trafico.length ? trafico.map((p) => `<div class="rd-puerto"><span class="rd-pn"><b>${esc(p.nombre)}</b>${p.alias ? ` <span class="ayuda">${esc(p.alias)}</span>` : ""}</span>
      <div class="pista"><div class="relleno" style="width:${(100 * (p.rx + p.tx)) / tope}%"></div></div><span class="rd-pv">↓ ${bits(p.rx)} · ↑ ${bits(p.tx)}</span></div>`).join("") : '<div class="ayuda">Sin tráfico medido todavía (hacen falta dos lecturas SNMP).</div>'}</div>

    <div class="cab-equipos rd-t"><h3>Historial</h3><span class="ayuda">Altas, bajas y cambios de IP</span></div>
    <div class="rd-eventos">${RED.eventos.map((e) => {
      const [txt, cls] = EVENTO_RED[e.tipo] || [e.tipo, "info"];
      return `<div class="tarjeta rd-evento"><span class="ins ${cls}">${txt}</span><b>${porMac[e.mac] ? esc(porMac[e.mac].nombre) : esc(e.nombre || e.mac)}</b><code>${esc(e.detalle)}</code><time>${fechaHora(e.ts)}</time></div>`;
    }).join("") || '<div class="ayuda">Todavía no ha pasado nada</div>'}</div>

    <div class="cab-equipos rd-t"><h3>Redes</h3><span class="ayuda">Rangos, VLAN y puertas de enlace</span></div>`;
  cont.querySelectorAll(".rd-conmutador").forEach((t) => t.addEventListener("click", () => abrir(t.dataset.id, t)));
}
window.pintarRed = pintarRed;
