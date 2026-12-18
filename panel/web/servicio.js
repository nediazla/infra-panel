let perfil = {};
const modulo = k => perfil.modulos?.[k] !== false;
function configurar(p) {
  perfil = p;
  $("#usuario").hidden = !p.cliente;
  EN_TABLET = modulo("tablet") && location.pathname.startsWith("/panel/");
  document.documentElement.classList.toggle("en-tablet", EN_TABLET);
  for (const [selector, visible] of [
    ['[data-v="red"]', modulo("unifi")], ['[data-v="accesos"], #v-accesos', modulo("accesos")], ['a[href="/seguridad/"]', modulo("seguridad")],
    [".d-cabe", modulo("donde_cabe")], [".d-riesgo, .panel:has(#d-wazuh)", modulo("wazuh")],
    ['[data-v="ajustes"]', p.cliente && p.rol === "admin"], ['[data-v="informe"]', p.cliente],
    ["#gestionado", p.cliente || !!p.marca], ["#cliente", !!p.marca],
    [".panel:has(#d-watts)", modulo("ilo")],
    ['.dash-seccion:has(+ .dash-gpus),.dash-gpus,.dash-red-equipos,.panel:has(#d-ping),.panel:has(#d-trafico)' , modulo("lab")]
  ]) document.querySelectorAll(selector).forEach(el => el.hidden = !visible);
  if (!modulo("accesos") && location.hash.startsWith("#accesos")) location.hash = "#inicio";
  if (p.marca) {
    $("#cliente").textContent = document.title = p.marca.nombre || "";
    if (["logo.png","logo.svg"].includes(p.marca.logo)) {
      const img = $("#marca-barra img");
      img.src = p.marca.logo;
      img.alt = p.marca.nombre;
    }
  }
}
async function guardarServicio(k, datos) {
  const r = await fetch("api/" + k, {method:"POST", headers:{"Content-Type":"application/json"}, body:JSON.stringify(datos)});
  if (!r.ok) { alert((await r.json()).error || "Acción denegada"); return false; }
  return true;
}
async function reconocerAlertas() {
  if (!$(".al-tarjeta")) return;
  const reconocidas = await api("api/reconocidas");
  document.querySelectorAll(".al-tarjeta").forEach(t => {
    const b = document.createElement("button");
    const quien = reconocidas[t.dataset.id];
    b.disabled = !!quien;
    b.textContent = quien ? "Reconocida por " + quien : "Reconocer";
    b.onclick = async e => {
      e.stopPropagation();
      if (await guardarServicio("reconocer",{host:t.dataset.id})) {
        b.disabled = true;
        b.textContent = "Reconocida por " + perfil.nombre;
      }
    };
    t.append(b);
  });
}
async function cargarAjustes() {
  const a = await api("api/ajustes"), c = a.correo || {}, v = $("#v-ajustes");
  const campo = (k,t,x="",tipo="text") => `<label>${t}<input name="${k}" type="${tipo}" value="${esc(String(x))}"></label>`;
  v.innerHTML = `<h2>Usuarios</h2>
    <p>${a.usuarios.map(u => esc(u.nombre)+" · "+esc(u.rol)).join(" / ")}</p>
    <form id="cuentas">${campo("nombre","Nombre nuevo o existente")}
    <label>Rol<select name="rol"><option>lector</option><option>operador</option><option>admin</option></select></label>
    ${campo("clave","Nueva clave (vacía para conservar)","","password")}
    <button>Guardar</button><button value="borrar">Eliminar</button></form>
    <h2>Correo</h2><form id="smtp">
    <label><input name="activo" type="checkbox" ${a.activo?"checked":""}> Activar avisos</label>
    ${campo("host","Servidor SMTP",c.host)}${campo("puerto","Puerto",c.puerto||587,"number")}
    <label>Seguridad<select name="tls"><option>STARTTLS</option><option ${c.tls?"selected":""}>TLS</option></select></label>
    ${campo("usuario","Usuario",c.usuario)}${campo("clave","Contraseña (vacía para conservar)","","password")}
    ${campo("remitente","Remitente",c.remitente,"email")}${campo("url","URL interna del panel",c.url,"url")}
    ${campo("tope","Correos por hora",c.tope||20,"number")}
    ${["critico","aviso","info"].map(k=>campo(k,"Destinos · "+k+" (separados por comas)",c.destinos?.[k])).join("")}
    <button>Guardar correo</button><button value="prueba">Guardar y enviar prueba</button></form><output></output>`;
  $("#cuentas").onsubmit = async e => {
    e.preventDefault();
    const datos = Object.fromEntries(new FormData(e.target));
    datos.borrar = e.submitter.value === "borrar";
    if (datos.borrar && !confirm("¿Eliminar a "+datos.nombre+"?")) return;
    if (await guardarServicio("usuarios",datos)) location.reload();
  };
  $("#smtp").onsubmit = async e => {
    e.preventDefault();
    const {activo,critico,aviso,info,tls,puerto,tope,...resto} = Object.fromEntries(new FormData(e.target));
    const correo = {...resto,tls:tls==="TLS",puerto:+puerto,tope:+tope,destinos:{critico,aviso,info}};
    if (!await guardarServicio("correo",{activo:!!activo,correo})) return;
    e.target.elements.clave.value = "";
    const prueba = e.submitter.value === "prueba";
    $("output",v).textContent = prueba ? (await guardarServicio("prueba",{})?"Prueba enviada":"Error en la prueba") : "Correo guardado";
  };
}
async function cargarInforme() {
  const mes = location.hash.match(/^#informe\?mes=(\d{4}-\d{2})$/)?.[1] || new Date().toLocaleDateString("sv-SE").slice(0,7);
  const d = await api("api/informe?mes="+mes);
  const tablaMes = (tit,filas) => `<table><thead><tr>${tit.map(t=>"<th>"+t+"</th>").join("")}</tr></thead><tbody>${filas.map(f=>"<tr>"+f.map(x=>"<td>"+esc(String(x??"—"))+"</td>").join("")+"</tr>").join("")}</tbody></table>`;
  $("#v-informe").innerHTML = `<h2>${esc(perfil.marca?.nombre||"Panel")} · ${mes}</h2>
    <input type="month" id="mes" value="${mes}"> <button id="imprimir">Imprimir</button>
    <h3>Disponibilidad por muestras</h3>${tablaMes(["Tipo","Identificador","Disponible"],d.filas.map(([tipo,id,p])=>[tipo,id,p+" %"]))}
    <h3>Incidencias</h3>${tablaMes(["Equipo","Incidencia","Inicio","Segundos en el mes","Reconocida por"],d.incidencias)}
    <h3>Actualizaciones y discos · última lectura del mes</h3>
    ${tablaMes(["Equipo","Pendientes","Parches",...(modulo("wazuh")?["Wazuh"]:[]),"Discos >80 %"],d.filas.filter(f=>f[3]).map(([,id,,x])=>[id,x.actualizaciones?.pendientes,x.actualizaciones?.paquetes?.join(", "),...(modulo("wazuh")?[Object.entries(x.wazuh||{}).map(([k,v])=>k+" "+v).join(", ")]:[]),x.discos.join(", ")]))}`;
  $("#mes").onchange = e => { location.hash="informe?mes="+e.target.value; };
  $("#imprimir").onclick = () => window.print();
}
window.addEventListener("hashchange",()=>{if (typeof vistaPrevia!=="undefined" && vistaPrevia==="informe" && location.hash.startsWith("#informe")) cargarInforme();});
