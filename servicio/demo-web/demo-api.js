// Demo pública del infra-panel (nd2tech.com/demos/infra-panel): la web REAL del panel sin servidor.
// Sustituye fetch("api/…") por respuestas de una empresa FICTICIA guardadas en datos.json (captura del panel
// con el simulador) y les da vida: horas al día, cifras que varían, gráficas de 24 h, informe e historial.
(() => {
  const real = window.fetch.bind(window);
  const datos = real("datos.json").then(r => r.json());
  const ahora = () => Date.now() / 1000;
  const reconocidas = {};
  // ruido determinista por clave: la misma hora da el mismo valor en cada llamada
  const hash = s => { let h = 2166136261; for (const c of s) h = Math.imul(h ^ c.charCodeAt(0), 16777619); return (h >>> 0) / 4294967296; };
  const ruido = (k, a) => (hash(k) * 2 - 1) * a;
  const jornada = t => { const h = (new Date(t * 1000).getHours() + new Date(t * 1000).getMinutes() / 60);
    return (h >= 9 && h < 14) || (h >= 16 && h < 19) ? 1 : (h >= 8 && h < 20) ? .6 : .25; };
  const json = (x, st = 200) => Promise.resolve(new Response(JSON.stringify(x), { status: st, headers: { "Content-Type": "application/json" } }));
  // desplaza las marcas de tiempo de la captura al momento actual
  const CLAVES_T = new Set(["ts", "recibido", "revisado", "t"]);
  function alDia(x, d) {
    if (Array.isArray(x)) return x.map(v => alDia(v, d));
    if (x && typeof x === "object") { const o = {}; for (const [k, v] of Object.entries(x)) o[k] = CLAVES_T.has(k) && typeof v === "number" ? v + d : alDia(v, d); return o; }
    return x;
  }
  function estado(D) {
    const t = ahora(), e = alDia(D.estado, t - D.estado.ts), q = Math.floor(t / 15);
    for (const n of e.nodos) {
      const r = n.reporte; if (!r) continue;
      const base = D.estado.nodos.find(x => x.id === n.id).reporte;
      r.cpu = Math.max(.3, Math.round((base.cpu * (.5 + jornada(t)) + ruido(n.id + q, base.cpu * .25)) * 10) / 10);
      r.memoria.usada = Math.min(r.memoria.total, base.memoria.usada * (1 + ruido(n.id + "m" + q, .03)));
      for (const i of r.red || []) { i.rx = Math.max(0, Math.round(i.rx * (.6 + jornada(t)) * (1 + ruido(n.id + "rx" + q, .4)))); i.tx = Math.round(i.rx * .6); }
      if (n.vm) n.vm.cpu = Math.max(.1, n.vm.cpu * (1 + ruido(n.id + "v" + q, .3)));
    }
    for (const g of e.servicios) for (const s of g.servicios) if (s.estado?.ok) s.estado.ms = Math.round(18 + hash(s.id + q) * 40);
    return e;
  }
  // serie de 24 h coherente con la lectura actual (picos en horario de oficina)
  function punto(n, t, conDisco) {
    const r = n.reporte, c = Math.min(85, r.cpu), m = 100 * r.memoria.usada / r.memoria.total, j = jornada(t), k = n.id + Math.floor(t / 60);
    const raiz = r.discos.find(d => d.punto === "/") || r.discos[0];
    const p = { t, cpu: Math.min(97, Math.max(.2, c * (.35 + .65 * j) + ruido(k, c * .15))), mem: Math.min(99, m * (.85 + .15 * j) + ruido(k + "m", 1.5)),
      rx: Math.max(0, 300 * j * (1 + ruido(k + "r", .5))), tx: Math.max(0, 180 * j * (1 + ruido(k + "t", .5))), ping: .3 + hash(k + "p") * .8,
      watts: null, temp: r.temperaturas?.[0]?.c ?? null, gpu: null, vram: null, gpu_temp: null, gpu_w: null };
    if (conDisco && raiz) p.disco = 100 * raiz.usado / raiz.total - (ahora() - t) / 86400 * .3;
    return p;
  }
  function historia(D, q) {
    const n = estado(D).nodos.find(x => x.id === q.get("host")); if (!n?.reporte) return [];
    const h = +q.get("horas") || 24, hasta = ahora(), paso = Math.max(30, h * 3600 / 288);
    const out = []; for (let t = hasta - h * 3600; t <= hasta; t += paso) out.push(punto(n, t, true)); return out;
  }
  function panorama(D, q) {
    const h = +q.get("horas") || 24, hasta = Math.floor(ahora() / 60) * 60, paso = Math.max(60, h * 3600 / 120), hosts = {};
    for (const n of estado(D).nodos) if (n.reporte) { hosts[n.id] = []; for (let t = hasta - h * 3600 + paso; t <= hasta; t += paso) hosts[n.id].push(punto(n, t)); }
    return { paso, desde: hasta - h * 3600, hasta, hosts };
  }
  function serviciosHistoria(D) {
    const e = estado(D), t = ahora(), uptime = {}, eventos = [];
    for (const g of e.servicios) for (const s of g.servicios) {
      const caido = s.estado && !s.estado.ok, horas = 1 + Math.floor(hash(s.id) * 5);
      uptime[s.id] = { h24: caido ? Math.round((100 - horas / .24) * 10) / 10 : 100, d7: caido ? Math.round((100 - horas / 1.68) * 100) / 100 : 99.9 + Math.round(hash(s.id + "7") * 10) / 100, desde: null };
      if (caido) eventos.push({ id: s.id, ok: false, ts: t - horas * 3600 + 600 });
      else if (hash(s.id + "e") > .7) eventos.push({ id: s.id, ok: true, ts: t - hash(s.id + "f") * 40000 }, { id: s.id, ok: false, ts: t - hash(s.id + "f") * 40000 - 420 });
    }
    return { uptime, eventos: eventos.sort((a, b) => b.ts - a.ts) };
  }
  function informe(D, mes) {
    const e = estado(D), filas = [], incidencias = [], fmt = t => new Date(t * 1000).toLocaleString("sv-SE").slice(0, 19);
    const hoy = new Date().toLocaleDateString("sv-SE").slice(0, 7), pasado = mes < hoy;
    for (const n of e.nodos.filter(n => n.tipo !== "internet")) {
      const mal = !pasado && n.alertas?.some(a => a.nivel === "critico");
      filas.push(["Equipo", n.id, mal ? Math.round((86 + hash(n.id + mes) * 10) * 100) / 100 : Math.round((99.5 + hash(n.id + mes) * .5) * 100) / 100,
        n.reporte ? { actualizaciones: n.reporte.actualizaciones, discos: n.reporte.discos.filter(d => d.usado / d.total > .8).map(d => `${d.punto} ${(100 * d.usado / d.total).toFixed(1)}%`) } : null]);
      for (const a of (!pasado && n.alertas) || []) if (a.nivel !== "info") {
        const ini = ahora() - (1 + hash(n.id + a.texto) * 70) * 3600;
        incidencias.push([n.id, a.texto, fmt(ini), Math.round(ahora() - ini), reconocidas[n.id] || null]);
      }
    }
    for (const g of e.servicios) for (const s of g.servicios) filas.push(["Servicio", s.id, s.estado?.ok || pasado ? 99.9 + Math.round(hash(s.id + mes) * 10) / 100 : 97.2]);
    return { filas: filas.sort((a, b) => (a[0] + a[1]).localeCompare(b[0] + b[1])), incidencias: incidencias.sort((a, b) => a[2].localeCompare(b[2])) };
  }
  window.fetch = async (url, opts = {}) => {
    const u = typeof url === "string" ? url : url.url;
    if (!u.startsWith("api/")) return real(url, opts);
    const D = await datos, [ruta, qs] = u.slice(4).split("?"), q = new URLSearchParams(qs || "");
    if ((opts.method || "GET").toUpperCase() === "POST") {
      if (ruta === "reconocer") { const b = JSON.parse(opts.body || "{}"); reconocidas[b.host] = "admin"; }
      if (["correo", "usuarios", "prueba"].includes(ruta)) setTimeout(() => alert("Esto es una demostración: no se guarda ni se envía nada."), 0);
      return json({ ok: true });
    }
    switch (ruta) {
      case "estado": return json(estado(D));
      case "perfil": return json(D.perfil);
      case "ajustes": return json(D.ajustes);
      case "reconocidas": return json(reconocidas);
      case "historia": return json(historia(D, q));
      case "panorama": return json(panorama(D, q));
      case "servicios_historia": return json(serviciosHistoria(D));
      case "informe": return json(informe(D, q.get("mes") || ""));
      default: return json({});
    }
  };
})();
