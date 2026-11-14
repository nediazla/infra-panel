// Tarjeta «Abierto a Internet» en la vista Red. Datos: ESTADO.expuesto (lo genera agente/expuesto.py desde el VPS: ss + ufw + Caddyfile).
// Envuelve pintarRed sin tocar su código, para no chocar con otros cambios en app.js.
(function () {
  const COLOR = { bajo: "var(--ok)", medio: "var(--aviso)", revisar: "var(--critico)" };
  const riesgo = (r) => `<span class="ins" style="color:${COLOR[r] || "var(--tenue)"}">${esc(r)}</span>`;

  function tarjeta() {
    const x = ESTADO && ESTADO.expuesto;
    if (!x || !Array.isArray(x.entradas) || !x.entradas.length) return "";
    const webs = x.entradas.filter((e) => e.tipo === "web").length;
    const puertos = x.entradas.filter((e) => e.tipo === "puerto").length;
    const revisar = x.entradas.filter((e) => e.riesgo === "revisar").length;
    const orden = { revisar: 0, medio: 1, bajo: 2 };
    const filas = [...x.entradas].sort((a, b) => (orden[a.riesgo] ?? 3) - (orden[b.riesgo] ?? 3) || a.entrada.localeCompare(b.entrada));
    return `<div class="panel" id="expuesto" style="margin-bottom:14px">
      <h2>Abierto a Internet</h2>
      <div class="red-cifras" style="display:flex;flex-wrap:wrap;align-items:center;gap:8px;margin-bottom:10px">
        <span class="chip"><b>${webs}</b> webs</span><span class="chip"><b>${puertos}</b> puertos</span>
        ${revisar ? `<span class="chip" style="color:var(--critico)"><b>${revisar}</b> sin catalogar</span>` : ""}
        <span class="ayuda">${esc(x.fuente || "")}${x.ts ? " · leído " + hace(x.ts) : ""}</span></div>
      ${tabla([
        { t: "Entrada", f: (e) => `<code>${esc(e.entrada)}</code>` },
        { t: "Servicio", f: (e) => `<b>${esc(e.servicio)}</b>` },
        { t: "Destino", f: (e) => esc(e.destino || "—") },
        { t: "Quién entra", f: (e) => esc(e.auth || "—") },
        { t: "Riesgo", f: (e) => riesgo(e.riesgo) },
        { t: "Notas", f: (e) => `<span class="ayuda">${esc(e.notas || "")}</span>` },
      ], filas)}
      ${(x.cerrados || []).length ? `<div class="ayuda" style="margin-top:10px">Escuchan pero NO están abiertos al exterior: ${x.cerrados.map((c) => `<code>${esc(c.nombre)}</code>`).join(", ")} (solo por la VPN).</div>` : ""}
      ${(x.fuera_del_homelab || []).length ? `<div class="ayuda" style="margin-top:6px">Fuera del homelab: ${x.fuera_del_homelab.map((f) => `<code>${esc(f.dominio)}</code> en ${esc(f.donde)}`).join(" · ")}.</div>` : ""}
    </div>`;
  }

  const original = window.pintarRed;
  if (typeof original !== "function") return;
  window.pintarRed = function () {
    original();
    const cont = $("#red");
    if (!cont || !RED) return;
    const h = tarjeta();
    if (h) cont.insertAdjacentHTML("afterbegin", h);
  };
})();
