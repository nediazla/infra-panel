//! Alertas de cada nodo: mismas condiciones, orden y textos que el `.py`.

use crate::py::{f, fmt0, s, texto, verdad};
use serde_json::{Value, json};

pub const OFFLINE_S: f64 = 95.0;
pub const SCRUTINY_VIEJO_S: i64 = 3 * 3600;
pub const SMART_TEMP_AVISO: f64 = 60.0;
pub const SMART_TEMP_CRITICO: f64 = 70.0;

fn add(a: &mut Vec<Value>, nivel: &str, t: String) {
    a.push(json!({"nivel": nivel, "texto": t}));
}

fn smart_estado(e: i64) -> &'static str {
    match e {
        1 => "SMART indica fallo",
        2 => "Scrutiny lo marca como fallando",
        3 => "SMART y Scrutiny indican fallo",
        _ => "fallo",
    }
}

pub fn alertas_ilo(a: &mut Vec<Value>, il: &Value) {
    if verdad(il.get("error")) {
        return add(a, "aviso", format!("iLO: {}", texto(il.get("error"))));
    }
    let salud = s(il, "salud");
    if salud != "OK" && salud != "–" {
        add(a, if salud == "Critical" { "critico" } else { "aviso" }, format!("Salud del servidor: {}", texto(il.get("salud"))));
    }
    if s(il, "encendido") != "On" {
        add(a, "info", "Servidor apagado (la iLO responde)".into());
    }
    for x in il.get("fuentes").and_then(Value::as_array).into_iter().flatten() {
        if s(x, "estado") != "Enabled" || s(x, "salud") != "OK" {
            add(a, "critico", format!("{}: {} ({})", texto(x.get("nombre")), texto(x.get("salud")), texto(x.get("estado"))));
        }
    }
    for x in il.get("ventiladores").and_then(Value::as_array).into_iter().flatten() {
        if s(x, "salud") != "OK" {
            add(a, "critico", format!("{}: {}", texto(x.get("nombre")), texto(x.get("salud"))));
        }
    }
    for t in il.get("temps").and_then(Value::as_array).into_iter().flatten() {
        if verdad(t.get("critico")) && f(t.get("c")) >= f(t.get("critico")) - 5.0 {
            add(
                a,
                "critico",
                format!("Temperatura {} {} °C (límite {} °C)", texto(t.get("sensor")), texto(t.get("c")), texto(t.get("critico"))),
            );
        }
    }
}

pub fn alertas_scrutiny(a: &mut Vec<Value>, sc: &Value, ahora: i64) {
    if verdad(sc.get("error")) {
        return add(a, "aviso", format!("Scrutiny: {}", texto(sc.get("error"))));
    }
    let discos = sc.get("discos").and_then(Value::as_array).cloned().unwrap_or_default();
    if discos.is_empty() {
        return add(a, "aviso", "Scrutiny: sin discos para este equipo".into());
    }
    for d in &discos {
        let base = if verdad(d.get("tipo")) { s(d, "tipo") } else { s(d, "nombre") };
        let mut nombre = format!("Disco {base}");
        if verdad(d.get("modelo")) {
            nombre += &format!(" ({})", s(d, "modelo"));
        }
        let temp = d.get("temp");
        if verdad(d.get("estado")) {
            add(a, "critico", format!("{nombre}: {}", smart_estado(d["estado"].as_i64().unwrap_or(-1))));
        } else if verdad(temp) && f(temp) >= SMART_TEMP_AVISO {
            let nivel = if f(temp) >= SMART_TEMP_CRITICO { "critico" } else { "aviso" };
            add(a, nivel, format!("{nombre} a {} °C", texto(temp)));
        }
    }
    let ultima = discos.iter().map(|d| d.get("lectura").and_then(Value::as_i64).unwrap_or(0)).max().unwrap_or(0);
    if ahora - ultima > SCRUTINY_VIEJO_S {
        add(a, "aviso", format!("Scrutiny: sin lecturas SMART desde hace {} h", (ahora - ultima).div_euclid(3600)));
    }
}

/// Alertas de un nodo. `ilo` es la lectura de su iLO (si el nodo tiene `ilo`), `sc` sus discos de Scrutiny.
pub fn alertas_de(
    nodo: &Value,
    rep: Option<&Value>,
    ping: Option<&Value>,
    sn: Option<&Value>,
    ilo: Option<&Value>,
    sc: Option<&Value>,
    ahora: f64,
) -> Vec<Value> {
    let mut a = Vec::new();
    let rep = rep.filter(|r| verdad(Some(r)));
    let recibido = |r: &Value| f(r.get("recibido"));
    if verdad(nodo.get("agente")) {
        match rep {
            None => add(&mut a, "aviso", "Agente sin instalar".into()),
            Some(r) if ahora - recibido(r) > OFFLINE_S => add(&mut a, "critico", "Sin datos del agente (caído o apagado)".into()),
            _ => {}
        }
    } else if verdad(nodo.get("ip"))
        && verdad(ping)
        && !verdad(ping.and_then(|p| p.get("ok")))
        && !verdad(nodo.get("apagable"))
    {
        // IoT y desconocidos pueden dormirse o irse: solo aviso
        let tipo = s(nodo, "tipo");
        add(&mut a, if tipo == "iot" || tipo == "desconocido" { "aviso" } else { "critico" }, "No responde a ping".into());
    }
    if verdad(nodo.get("snmp"))
        && let Some(sn) = sn
        && verdad(sn.get("error"))
    {
        add(&mut a, "aviso", format!("SNMP: {}", texto(sn.get("error"))));
    }
    if verdad(nodo.get("ilo"))
        && let Some(il) = ilo.filter(|i| verdad(Some(i)))
    {
        alertas_ilo(&mut a, il);
    }
    let Some(rep) = rep.filter(|r| ahora - recibido(r) <= OFFLINE_S) else { return a };
    if let Some(sc) = sc.filter(|x| verdad(Some(x))) {
        // solo con el equipo encendido: apagado, Scrutiny tampoco lee
        alertas_scrutiny(&mut a, sc, ahora as i64);
    }
    let cpu = f(rep.get("cpu"));
    if cpu > 90.0 {
        add(&mut a, "aviso", format!("CPU al {}%", fmt0(cpu)));
    }
    let m = rep.get("memoria").cloned().unwrap_or(Value::Null);
    let (usada, total) = (f(m.get("usada")), f(m.get("total")));
    if total > 0.0 && usada / total > 0.9 {
        add(&mut a, "aviso", format!("RAM al {}%", fmt0(100.0 * usada / total)));
    }
    for d in rep.get("discos").and_then(Value::as_array).into_iter().flatten() {
        let total = f(d.get("total"));
        if total <= 0.0 {
            continue;
        }
        let uso = 100.0 * f(d.get("usado")) / total;
        if uso > 85.0 {
            add(&mut a, if uso > 95.0 { "critico" } else { "aviso" }, format!("Disco {} al {}%", texto(d.get("punto")), fmt0(uso)));
        }
    }
    let ignorar: Vec<&str> =
        nodo.get("ignorar_servicios").and_then(Value::as_array).map(|v| v.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let caidos: Vec<String> = rep
        .get("servicios")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|x| s(x, "activo") == "failed" && !ignorar.contains(&s(x, "unidad")))
        .map(|x| texto(x.get("unidad")))
        .collect();
    if !caidos.is_empty() {
        add(&mut a, "critico", format!("Servicios caídos: {}", caidos.join(", ")));
    }
    for c in rep.get("docker").and_then(Value::as_array).into_iter().flatten() {
        let (estado, detalle) = (s(c, "estado"), s(c, "detalle"));
        if estado == "restarting" || estado == "dead" || (estado == "exited" && !detalle.contains("Exited (0)")) {
            add(&mut a, "aviso", format!("Contenedor {}: {}", texto(c.get("nombre")), texto(c.get("detalle"))));
        }
        if detalle.contains("unhealthy") {
            add(&mut a, "info", format!("Contenedor {} unhealthy", texto(c.get("nombre"))));
        }
    }
    let act = rep.get("actualizaciones").cloned().unwrap_or(Value::Null);
    if verdad(act.get("seguridad")) {
        add(&mut a, "aviso", format!("{} actualizaciones de seguridad", texto(act.get("seguridad"))));
    }
    if verdad(act.get("pendientes")) {
        add(&mut a, "info", format!("{} actualizaciones pendientes", texto(act.get("pendientes"))));
    }
    if verdad(act.get("reinicio")) {
        add(&mut a, "info", "Reinicio pendiente".into());
    }
    for t in rep.get("temperaturas").and_then(Value::as_array).into_iter().flatten() {
        let c = f(t.get("c"));
        if c > 85.0 {
            add(&mut a, "aviso", format!("Temperatura {} {} °C", texto(t.get("sensor")), fmt0(c)));
        }
    }
    let vms = rep.get("proxmox").and_then(|p| p.get("vms")).and_then(Value::as_array).cloned().unwrap_or_default();
    for vm in &vms {
        let id = format!("VM {} {}", texto(vm.get("vmid")), texto(vm.get("nombre")));
        if verdad(vm.get("arranque")) && s(vm, "estado") != "running" {
            add(&mut a, "critico", format!("{id} parada"));
        } else if f(vm.get("cpu")) > 90.0 {
            add(&mut a, "aviso", format!("{id} al {}% de CPU", fmt0(f(vm.get("cpu")))));
        }
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn al(nivel: &str, t: &str) -> Value {
        json!({"nivel": nivel, "texto": t})
    }

    fn reporte() -> Value {
        json!({"recibido": 1000, "cpu": 0, "memoria": {"usada": 0, "total": 100}, "discos": [], "servicios": [],
               "actualizaciones": {}, "temperaturas": []})
    }

    fn nodo() -> Value {
        json!({"id": "ejemplo", "agente": true})
    }

    fn evaluar(rep: &Value) -> Vec<Value> {
        alertas_de(&nodo(), Some(rep), None, None, None, None, 1000.0)
    }

    #[test]
    fn reporte_sano() {
        assert_eq!(evaluar(&reporte()), Vec::<Value>::new());
    }

    #[test]
    fn cpu_umbral_estricto() {
        for (v, e) in [(89, Vec::<Value>::new()), (90, Vec::<Value>::new()), (91, vec![al("aviso", "CPU al 91%")])] {
            let mut r = reporte();
            r["cpu"] = json!(v);
            assert_eq!(evaluar(&r), e);
        }
    }

    #[test]
    fn memoria_umbral_estricto() {
        for (v, e) in [(89, Vec::<Value>::new()), (90, Vec::<Value>::new()), (91, vec![al("aviso", "RAM al 91%")])] {
            let mut r = reporte();
            r["memoria"]["usada"] = json!(v);
            assert_eq!(evaluar(&r), e);
        }
    }

    #[test]
    fn disco_umbrales_aviso_y_critico() {
        for (uso, nivel) in [(84, None), (85, None), (86, Some("aviso")), (95, Some("aviso")), (96, Some("critico"))] {
            let mut r = reporte();
            r["discos"] = json!([{"punto": "/", "usado": uso, "total": 100}]);
            let e: Vec<Value> = nivel.map(|n| al(n, &format!("Disco / al {uso}%"))).into_iter().collect();
            assert_eq!(evaluar(&r), e);
        }
    }

    #[test]
    fn varios_discos() {
        let mut r = reporte();
        r["discos"] = json!([{"punto": "/", "usado": 86, "total": 100}, {"punto": "/datos", "usado": 96, "total": 100}]);
        assert_eq!(evaluar(&r), vec![al("aviso", "Disco / al 86%"), al("critico", "Disco /datos al 96%")]);
    }

    #[test]
    fn temperatura_umbral_estricto() {
        for v in [84, 85, 86] {
            let mut r = reporte();
            r["temperaturas"] = json!([{"sensor": "CPU", "c": v}]);
            let e = if v > 85 { vec![al("aviso", "Temperatura CPU 86 °C")] } else { Vec::<Value>::new() };
            assert_eq!(evaluar(&r), e);
        }
    }

    #[test]
    fn agente_sin_reporte() {
        assert_eq!(alertas_de(&nodo(), None, None, None, None, None, 1000.0), vec![al("aviso", "Agente sin instalar")]);
        assert_eq!(alertas_de(&nodo(), Some(&json!({})), None, None, None, None, 1000.0), vec![al("aviso", "Agente sin instalar")]);
    }

    #[test]
    fn antiguedad_limite_y_reporte_caducado() {
        for edad in [94.0, 95.0, 96.0] {
            let mut r = reporte();
            r["cpu"] = json!(99);
            r["recibido"] = json!(1000.0 - edad);
            let e = if edad > OFFLINE_S {
                vec![al("critico", "Sin datos del agente (caído o apagado)")]
            } else {
                vec![al("aviso", "CPU al 99%")]
            };
            assert_eq!(evaluar(&r), e);
        }
    }

    #[test]
    fn ping_caido_segun_tipo() {
        for (tipo, nivel) in [("servidor", "critico"), ("iot", "aviso"), ("desconocido", "aviso")] {
            let n = json!({"ip": "192.0.2.1", "tipo": tipo});
            assert_eq!(alertas_de(&n, None, Some(&json!({"ok": false})), None, None, None, 1000.0), vec![al(nivel, "No responde a ping")]);
        }
    }

    #[test]
    fn ping_sin_alerta() {
        for (n, p) in [
            (json!({"ip": "192.0.2.1", "tipo": "servidor"}), Some(json!({"ok": true}))),
            (json!({"ip": "192.0.2.1", "tipo": "servidor"}), None),
            (json!({"ip": "192.0.2.1", "apagable": true}), Some(json!({"ok": false}))),
            (json!({}), Some(json!({"ok": false}))),
        ] {
            assert_eq!(alertas_de(&n, None, p.as_ref(), None, None, None, 1000.0), Vec::<Value>::new());
        }
    }

    #[test]
    fn ping_caido_no_sustituye_reporte_del_agente() {
        assert_eq!(alertas_de(&nodo(), Some(&reporte()), Some(&json!({"ok": false})), None, None, None, 1000.0), Vec::<Value>::new());
    }

    #[test]
    fn error_snmp() {
        assert_eq!(
            alertas_de(&json!({"snmp": true}), None, None, Some(&json!({"error": "sin respuesta"})), None, None, 1000.0),
            vec![al("aviso", "SNMP: sin respuesta")]
        );
    }

    #[test]
    fn integra_alertas_ilo_sin_reporte() {
        let n = json!({"id": "ejemplo", "ilo": true});
        assert_eq!(
            alertas_de(&n, None, None, None, Some(&json!({"error": "sin respuesta"})), None, 1000.0),
            vec![al("aviso", "iLO: sin respuesta")]
        );
    }

    #[test]
    fn totales_cero() {
        let mut r = reporte();
        r["memoria"] = json!({"usada": 0, "total": 0});
        assert_eq!(evaluar(&r), Vec::<Value>::new());
        let mut r = reporte();
        r["discos"] = json!([{"punto": "/", "usado": 0, "total": 0}]);
        assert_eq!(evaluar(&r), Vec::<Value>::new());
        let mut r = reporte();
        r["memoria"] = json!({"usada": 10, "total": 0});
        r["discos"] = json!([{"punto": "/vacio", "usado": 10, "total": 0}, {"punto": "/datos", "usado": 96, "total": 100}]);
        r["cpu"] = json!(99);
        assert_eq!(evaluar(&r), vec![al("aviso", "CPU al 99%"), al("critico", "Disco /datos al 96%")]);
    }

    #[test]
    fn servicios_docker_actualizaciones_y_vms() {
        let mut r = reporte();
        r["servicios"] = json!([{"unidad": "a.service", "activo": "failed"}, {"unidad": "b.service", "activo": "failed"}, {"unidad": "c", "activo": "active"}]);
        r["docker"] = json!([{"nombre": "x", "estado": "exited", "detalle": "Exited (1) 2 hours ago"},
                             {"nombre": "y", "estado": "exited", "detalle": "Exited (0) ago"},
                             {"nombre": "z", "estado": "running", "detalle": "Up 2 h (unhealthy)"}]);
        r["actualizaciones"] = json!({"seguridad": 3, "pendientes": 10, "reinicio": true});
        r["proxmox"] = json!({"vms": [{"vmid": 101, "nombre": "web", "arranque": true, "estado": "stopped", "cpu": 0},
                                      {"vmid": 102, "nombre": "gpu", "arranque": false, "estado": "running", "cpu": 95.4}]});
        let n = json!({"id": "x", "agente": true, "ignorar_servicios": ["b.service"]});
        assert_eq!(
            alertas_de(&n, Some(&r), None, None, None, None, 1000.0),
            vec![
                al("critico", "Servicios caídos: a.service"),
                al("aviso", "Contenedor x: Exited (1) 2 hours ago"),
                al("info", "Contenedor z unhealthy"),
                al("aviso", "3 actualizaciones de seguridad"),
                al("info", "10 actualizaciones pendientes"),
                al("info", "Reinicio pendiente"),
                al("critico", "VM 101 web parada"),
                al("aviso", "VM 102 gpu al 95% de CPU"),
            ]
        );
    }

    // ---- iLO ----
    fn il() -> Value {
        json!({"salud": "OK", "encendido": "On", "fuentes": [], "ventiladores": [], "temps": []})
    }
    fn ev_ilo(i: &Value) -> Vec<Value> {
        let mut a = Vec::<Value>::new();
        alertas_ilo(&mut a, i);
        a
    }

    #[test]
    fn ilo_salud_normal_o_desconocida() {
        for salud in ["OK", "–"] {
            let mut i = il();
            i["salud"] = json!(salud);
            assert_eq!(ev_ilo(&i), Vec::<Value>::new());
        }
    }

    #[test]
    fn ilo_error_termina_sin_exigir_otros_campos() {
        let mut a = vec![al("info", "previa")];
        alertas_ilo(&mut a, &json!({"error": "sin respuesta"}));
        assert_eq!(a, vec![al("info", "previa"), al("aviso", "iLO: sin respuesta")]);
    }

    #[test]
    fn ilo_salud_anomala() {
        for (salud, nivel) in [("Critical", "critico"), ("Warning", "aviso")] {
            let mut i = il();
            i["salud"] = json!(salud);
            assert_eq!(ev_ilo(&i), vec![al(nivel, &format!("Salud del servidor: {salud}"))]);
        }
    }

    #[test]
    fn ilo_servidor_apagado() {
        let mut i = il();
        i["encendido"] = json!("Off");
        assert_eq!(ev_ilo(&i), vec![al("info", "Servidor apagado (la iLO responde)")]);
    }

    #[test]
    fn ilo_fuentes() {
        for (estado, salud) in [("Enabled", "OK"), ("Disabled", "OK"), ("Enabled", "Warning")] {
            let mut i = il();
            i["fuentes"] = json!([{"nombre": "Fuente 1", "estado": estado, "salud": salud}]);
            let e = if (estado, salud) == ("Enabled", "OK") { Vec::<Value>::new() } else { vec![al("critico", &format!("Fuente 1: {salud} ({estado})"))] };
            assert_eq!(ev_ilo(&i), e);
        }
    }

    #[test]
    fn ilo_ventiladores() {
        for salud in ["OK", "Warning", "Critical"] {
            let mut i = il();
            i["ventiladores"] = json!([{"nombre": "Ventilador 1", "salud": salud}]);
            let e = if salud == "OK" { Vec::<Value>::new() } else { vec![al("critico", &format!("Ventilador 1: {salud}"))] };
            assert_eq!(ev_ilo(&i), e);
        }
    }

    #[test]
    fn ilo_temperatura_margen_inclusivo_y_sin_limite() {
        for (c, limite, dispara) in [(84, json!(90), false), (85, json!(90), true), (90, json!(90), true), (99, json!(null), false), (99, json!(0), false)] {
            let mut i = il();
            i["temps"] = json!([{"sensor": "Entrada", "c": c, "critico": limite}]);
            let e = if dispara { vec![al("critico", &format!("Temperatura Entrada {c} °C (límite {} °C)", texto(Some(&limite))))] } else { Vec::<Value>::new() };
            assert_eq!(ev_ilo(&i), e);
        }
    }

    // ---- Scrutiny ----
    fn sc_de(estado: i64, temp: i64, host: &str) -> Value {
        let est = json!({"ts": 1000, "hosts": crate::scrutiny::resumir(&crate::scrutiny::resumen_ejemplo(estado, temp, "1970-01-01T00:16:40Z", host))});
        crate::scrutiny::de_nodo(&json!({"id": "dl380", "scrutiny": true}), &est).unwrap()
    }
    fn ev_sc(sc: &Value, ahora: i64) -> Vec<Value> {
        let mut a = Vec::<Value>::new();
        alertas_scrutiny(&mut a, sc, ahora);
        a
    }

    #[test]
    fn scrutiny_disco_sano_sin_alertas() {
        assert_eq!(ev_sc(&sc_de(0, 37, "dl380"), 1000), Vec::<Value>::new());
    }

    #[test]
    fn scrutiny_fallo_smart_es_critico() {
        assert_eq!(ev_sc(&sc_de(1, 37, "dl380"), 1000), vec![al("critico", "Disco cciss,0 (Lexar 512GB SSD): SMART indica fallo")]);
    }

    #[test]
    fn scrutiny_temperatura() {
        for (t, nivel) in [(59, None), (60, Some("aviso")), (70, Some("critico"))] {
            let e: Vec<Value> = nivel.map(|n| al(n, &format!("Disco cciss,0 (Lexar 512GB SSD) a {t} °C"))).into_iter().collect();
            assert_eq!(ev_sc(&sc_de(0, t, "dl380"), 1000), e);
        }
    }

    #[test]
    fn scrutiny_lectura_vieja() {
        assert_eq!(ev_sc(&sc_de(0, 37, "dl380"), 1000 + 4 * 3600), vec![al("aviso", "Scrutiny: sin lecturas SMART desde hace 4 h")]);
    }

    #[test]
    fn scrutiny_error_y_host_sin_discos() {
        let err = crate::scrutiny::de_nodo(&json!({"id": "dl380", "scrutiny": true}), &json!({"ts": 1, "error": "timed out"})).unwrap();
        assert_eq!(ev_sc(&err, 1000), vec![al("aviso", "Scrutiny: timed out")]);
        assert_eq!(ev_sc(&sc_de(0, 37, "otro"), 1000), vec![al("aviso", "Scrutiny: sin discos para este equipo")]);
    }

    #[test]
    fn scrutiny_apagado_no_alerta() {
        let err = json!({"ts": 1, "error": "timed out"});
        let n = json!({"id": "dl380", "agente": true, "scrutiny": true});
        assert_eq!(alertas_de(&n, None, None, None, None, Some(&err), 1000.0), vec![al("aviso", "Agente sin instalar")]);
    }
}
