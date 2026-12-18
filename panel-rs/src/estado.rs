//! `/api/estado`: topología + reportes + ping/SNMP/iLO/Scrutiny/UniFi + alertas, como `estado()` del `.py`.

use crate::alertas::{OFFLINE_S, alertas_de};
use crate::global::{Global, l};
use crate::py::{f, s, verdad};
use crate::unifi::{MOVIL, UNIFI_AP, nombre_cliente};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const VIRTUALES: [&str; 3] = ["internet", "wifi", "vswitch"]; // nodos de agrupación, no equipos
const WIFIS: [&str; 2] = ["wifi-router", UNIFI_AP]; // un equipo colgado de una de estas WiFi se mueve a la que de verdad usa

type Nodo = Map<String, Value>;

/// Mbps negociados (ifHighSpeed) de un puerto del switch, o 0 si no se sabe o el puerto está caído.
pub fn velocidad_puerto(sn: Option<&Value>, nombre: &str) -> Value {
    for pt in sn.and_then(|x| x.get("puertos")).and_then(Value::as_array).into_iter().flatten() {
        if s(pt, "nombre") == nombre && verdad(pt.get("up")) {
            return pt.get("velocidad").cloned().unwrap_or(json!(0));
        }
    }
    json!(0)
}

fn normal(x: &str) -> String {
    x.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

fn ns<'a>(n: &'a Nodo, k: &str) -> &'a str {
    n.get(k).and_then(Value::as_str).unwrap_or("")
}

fn mac_min(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_lowercase()
}

pub fn estado(g: &Global, ahora: f64) -> Value {
    let topo = g.datos.topo.get();
    let mut nodos: Vec<Nodo> =
        topo.get("nodos").and_then(Value::as_array).into_iter().flatten().filter_map(|n| n.as_object().cloned()).collect();
    let mut ids: HashSet<String> = nodos.iter().map(|n| ns(n, "id").to_string()).collect();
    let enlaces = topo.get("enlaces").cloned().unwrap_or(json!([]));
    let reps = l(&g.reportes).clone();
    let pings = l(&g.pings).clone();
    let snmp = l(&g.snmp).clone();
    let config = g.datos.config.get(); let activo = |k| crate::gestion::activo(&config,k);
    let ilo = l(&g.ilo).clone();
    let scrutiny = l(&g.scrutiny).clone();
    let serv_estado = l(&g.serv_estado).clone();
    // agentes que reportan pero no están en la topología: se añaden solos
    for nombre in reps.keys() {
        if !ids.contains(nombre) {
            nodos.push(json!({"id": nombre, "nombre": nombre, "tipo": "servidor", "agente": true, "auto": true}).as_object().unwrap().clone());
            ids.insert(nombre.clone());
        }
    }
    // VMs: se cuelgan de su hipervisor por MAC; las VMs sin agente aparecen igualmente
    let mut mac_a_nodo: HashMap<String, String> = HashMap::new();
    for (nombre, r) in &reps {
        for i in r.get("red").and_then(Value::as_array).into_iter().flatten() {
            if verdad(i.get("mac")) {
                mac_a_nodo.insert(mac_min(i.get("mac")), nombre.clone());
            }
        }
    }
    let mut por_nombre: HashMap<String, String> = HashMap::new();
    for n in &nodos {
        por_nombre.insert(normal(ns(n, "id")), ns(n, "id").to_string());
    }
    for n in &nodos {
        por_nombre.insert(normal(ns(n, "nombre")), ns(n, "id").to_string());
    }
    // WiFi: lo que el AP UniFi tiene conectado cuelga de él; lo demás, de la WiFi del router (datos de hace < 5 min)
    if activo("unifi") {
        let reg = g.datos.registro.get(); // fuera del candado: puede leer disco
        let u = l(&g.unifi);
        if ids.contains(UNIFI_AP) && ahora - u.ts < 300.0 {
            let mut macs_agente: HashMap<&str, HashSet<String>> = HashMap::new();
            for (m, nombre) in &mac_a_nodo {
                macs_agente.entry(nombre.as_str()).or_default().insert(m.clone());
            }
            for n in nodos.iter_mut() {
                if !WIFIS.contains(&ns(n, "padre")) || !n.get("padre").is_some_and(Value::is_string) {
                    continue;
                }
                let mut macs: HashSet<String> = HashSet::from([mac_min(n.get("mac"))]);
                if let Some(m) = macs_agente.get(ns(n, "id")) {
                    macs.extend(m.iter().cloned());
                }
                let ip_en = n.get("ip").and_then(Value::as_str).is_some_and(|ip| u.ips.contains(ip));
                let en_ap = macs.iter().any(|m| u.macs.contains(m)) || (ip_en && !verdad(n.get("mac")));
                n.insert("padre".into(), json!(if en_ap { UNIFI_AP } else { "wifi-router" }));
                n.insert("punteado".into(), json!(true));
                if en_ap {
                    n.insert("enlace".into(), json!("WiFi UniFi"));
                    n.insert("_en_ap".into(), json!(true));
                } else if n.get("enlace").and_then(Value::as_str) == Some("WiFi UniFi") {
                    n.shift_remove("enlace");
                }
            }
            // lo que va detrás del extensor (MAC-NAT) también cuenta como conectado
            for n in nodos.iter_mut() {
                if n.get("ip").and_then(Value::as_str).is_some_and(|ip| u.ips.contains(ip)) {
                    n.insert("_en_ap".into(), json!(true));
                }
            }
            // lo conectado al AP que no es ningún equipo conocido: aparece solo mientras esté
            let mut conocidas: HashSet<String> = nodos.iter().map(|n| mac_min(n.get("mac"))).collect();
            conocidas.extend(mac_a_nodo.keys().cloned());
            let ips: HashSet<String> =
                nodos.iter().filter(|n| verdad(n.get("ip"))).filter_map(|n| n.get("ip").and_then(Value::as_str).map(String::from)).collect();
            for c in &u.lista {
                let mac = mac_min(c.get("macAddress"));
                let ip = c.get("ipAddress").cloned().unwrap_or(Value::Null);
                if mac.is_empty() || conocidas.contains(&mac) || ip.as_str().is_some_and(|i| ips.contains(i)) {
                    continue;
                }
                let guardado = reg.get(&mac).and_then(|d| d.get("nombre")).filter(|x| verdad(Some(x))).and_then(Value::as_str);
                let cli = nombre_cliente(c);
                let nombre = guardado.map(String::from).unwrap_or(if cli.is_empty() { "Desconocido".into() } else { cli });
                let id = format!("wifi-{}", mac.replace(':', ""));
                nodos.push(
                    json!({"id": id, "nombre": nombre, "tipo": if MOVIL.is_match(&nombre) { "movil" } else { "desconocido" },
                           "ip": ip, "mac": mac, "padre": UNIFI_AP, "enlace": "WiFi UniFi", "punteado": true, "auto": true, "_en_ap": true,
                           "so": "visto por el AP UniFi (no está en la topología)"})
                    .as_object()
                    .unwrap()
                    .clone(),
                );
                ids.insert(id);
            }
        }
    }
    for (nombre, r) in &reps {
        let vms = r.get("proxmox").filter(|p| verdad(Some(p))).and_then(|p| p.get("vms")).and_then(Value::as_array).cloned().unwrap_or_default();
        for vm in vms {
            let por_mac = vm.get("macs").and_then(Value::as_array).into_iter().flatten().find_map(|m| m.as_str().and_then(|m| mac_a_nodo.get(m)));
            let mut hijo = por_mac.cloned().filter(|h| !h.is_empty()).or_else(|| por_nombre.get(&normal(s(&vm, "nombre"))).cloned());
            if hijo.is_none() {
                let h = format!("{nombre}/vm{}", crate::py::texto(vm.get("vmid")));
                if !ids.contains(&h) {
                    let tipo = if s(&vm, "tipo") == "lxc" { "lxc" } else { "vm" };
                    nodos.push(
                        json!({"id": h, "nombre": vm.get("nombre"), "tipo": tipo, "auto": true, "sin_agente": true, "vm": vm})
                            .as_object()
                            .unwrap()
                            .clone(),
                    );
                    ids.insert(h.clone());
                }
                hijo = Some(h);
            }
            let hijo = hijo.unwrap();
            for n in nodos.iter_mut() {
                if ns(n, "id") == hijo {
                    if !verdad(n.get("padre")) || verdad(n.get("auto_padre")) {
                        n.insert("padre".into(), json!(nombre));
                        n.insert("auto_padre".into(), json!(true));
                    }
                    if !n.contains_key("enlace") {
                        n.insert("enlace".into(), json!(format!("VM {}", crate::py::texto(vm.get("vmid")))));
                    }
                    n.insert("vm".into(), vm.clone());
                }
            }
        }
    }
    // puertos del switch por MAC (en ambos sentidos: hijos del switch y su propio padre)
    let macs_de = |n: &Nodo| -> Vec<String> {
        let mut m: Vec<String> = reps
            .get(ns(n, "id"))
            .and_then(|r| r.get("red"))
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|i| mac_min(i.get("mac")))
            .collect();
        if verdad(n.get("mac")) {
            m.push(mac_min(n.get("mac")));
        }
        m
    };
    let indice: HashMap<String, usize> = nodos.iter().enumerate().map(|(i, n)| (ns(n, "id").to_string(), i)).collect();
    for (sid, sn) in &snmp {
        let tabla = sn.get("macs").and_then(Value::as_object).cloned().unwrap_or_default();
        let buscar = |macs: Vec<String>| macs.into_iter().find_map(|m| tabla.get(&m).cloned());
        for i in 0..nodos.len() {
            let n = &nodos[i];
            if n.get("padre").and_then(Value::as_str) == Some(sid.as_str()) {
                if let Some(p) = buscar(macs_de(n)).filter(|p| verdad(Some(p))) {
                    let ps = crate::py::texto(Some(&p));
                    let enlace = if verdad(n.get("cable")) { format!("{} · {ps}", crate::py::texto(n.get("cable"))) } else { ps.clone() };
                    let vel = velocidad_puerto(Some(sn), &ps);
                    let n = &mut nodos[i];
                    n.insert("enlace".into(), json!(enlace));
                    n.insert("enlace_vel".into(), vel);
                }
            } else if ns(n, "id") == sid
                && let Some(&pi) = n.get("padre").and_then(Value::as_str).and_then(|p| indice.get(p))
                && let Some(p) = buscar(macs_de(&nodos[pi])).filter(|p| verdad(Some(p)))
            {
                let ps = crate::py::texto(Some(&p));
                let vel = velocidad_puerto(Some(sn), &ps);
                let n = &mut nodos[i];
                n.insert("enlace".into(), json!(ps));
                n.insert("enlace_vel".into(), vel);
            }
        }
    }
    let mut resumen = json!({"total": 0, "ok": 0, "critico": 0, "aviso": 0, "info": 0});
    for n in nodos.iter_mut() {
        let id = ns(n, "id").to_string();
        let rep = reps.get(&id).cloned();
        n.insert("reporte".into(), rep.clone().unwrap_or(Value::Null));
        if let Some(r) = rep.as_ref().filter(|r| verdad(Some(r)))
            && let Some(gp) = r.get("gpus")
        {
            n.insert("gpus".into(), gp.clone());
        }
        let p = pings.get(&id).filter(|p| verdad(Some(p)) && ahora - f(p.get("ts")) <= 120.0).cloned();
        n.insert("ping".into(), p.clone().unwrap_or(Value::Null));
        let en_ap = n.shift_remove("_en_ap").is_some_and(|v| verdad(Some(&v)));
        if en_ap && !(p.as_ref().is_some_and(|p| verdad(p.get("ok")))) {
            n.insert("ping".into(), json!({"ok": true, "ms": null, "ts": ahora, "unifi": true}));
        }
        let sn = snmp.get(&id);
        let snmp_vista = if verdad(n.get("snmp")) {
            let mut m = sn.and_then(Value::as_object).cloned().unwrap_or_default();
            m.shift_remove("macs");
            Value::Object(m)
        } else {
            Value::Null
        };
        n.insert("snmp".into(), snmp_vista);
        if !activo("ilo") {n.remove("ilo");} if !activo("scrutiny"){n.remove("scrutiny");}
        let il = if verdad(n.get("ilo")) { ilo.get(&id).cloned().unwrap_or(Value::Null) } else { Value::Null };
        if activo("ilo") { n.insert("ilo_datos".into(), il.clone()); }
        let nodo_v = Value::Object(n.clone());
        let smart = crate::scrutiny::de_nodo(&nodo_v, &scrutiny);
        if activo("scrutiny") { n.insert("smart".into(), smart.clone().unwrap_or(Value::Null)); }
        let nodo_v = Value::Object(n.clone());
        let ping_v = n.get("ping").cloned().unwrap_or(Value::Null);
        let ilo_alertas = if verdad(n.get("ilo")) { ilo.get(&id) } else { None };
        let alertas = alertas_de(
            &nodo_v,
            rep.as_ref(),
            Some(&ping_v).filter(|p| !p.is_null()),
            sn,
            ilo_alertas,
            smart.as_ref(),
            ahora,
        );
        let niveles: HashSet<String> = alertas.iter().map(|x| s(x, "nivel").to_string()).collect();
        let mut salud = if niveles.contains("critico") {
            "critico"
        } else if niveles.contains("aviso") {
            "aviso"
        } else {
            "ok"
        };
        let ping_ok = ping_v.get("ok").is_some_and(|o| verdad(Some(o)));
        let vm_corre = n.get("vm").is_some_and(|vm| s(vm, "estado") == "running");
        if verdad(n.get("sin_agente")) {
            salud = if vm_corre { "ok" } else { "apagado" };
        } else if verdad(n.get("apagable")) && verdad(Some(&ping_v)) && !ping_ok {
            salud = "apagado";
        }
        n.insert("alertas".into(), json!(alertas));
        n.insert("salud".into(), json!(salud));
        let online = rep.as_ref().is_some_and(|r| verdad(Some(r)) && ahora - f(r.get("recibido")) <= OFFLINE_S)
            || ping_ok
            || (verdad(n.get("sin_agente")) && vm_corre);
        n.insert("online".into(), json!(online));
        if !VIRTUALES.contains(&ns(n, "tipo")) {
            resumen["total"] = json!(resumen["total"].as_i64().unwrap() + 1);
            if salud == "ok" || salud == "apagado" {
                resumen["ok"] = json!(resumen["ok"].as_i64().unwrap() + 1);
            }
        }
        for x in &alertas {
            let k = s(x, "nivel");
            resumen[k] = json!(resumen[k].as_i64().unwrap_or(0) + 1);
        }
    }
    let salud_nodo: HashMap<String, Value> = nodos.iter().map(|n| (ns(n, "id").to_string(), n["salud"].clone())).collect();
    let servicios: Vec<Value> = g
        .datos
        .servicios
        .get()
        .get("grupos")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|gr| {
            let lista: Vec<Value> = gr
                .get("servicios")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|sv| {
                    let mut m = sv.as_object().cloned().unwrap_or_default();
                    m.insert("estado".into(), serv_estado.get(s(sv, "id")).cloned().unwrap_or(Value::Null));
                    let host = sv.get("host").and_then(Value::as_str).and_then(|h| salud_nodo.get(h)).cloned().unwrap_or(Value::Null);
                    m.insert("salud_host".into(), host);
                    Value::Object(m)
                })
                .collect();
            json!({"nombre": gr.get("nombre"), "servicios": lista})
        })
        .collect();
    let mut resultado = json!({
        "ts": ahora as i64, "nodos": nodos, "enlaces": enlaces, "redes": g.datos.redes.get(), "resumen": resumen,
        "servicios": servicios, "wazuh": g.datos.wazuh.get(), "expuesto": g.datos.expuesto.get(),
    });
    if !activo("wazuh"){resultado.as_object_mut().unwrap().remove("wazuh");}
    resultado
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn reporte() -> Value {
        json!({"recibido": 1000, "cpu": 0, "memoria": {"usada": 0, "total": 100}, "discos": [], "servicios": [],
               "actualizaciones": {}, "temperaturas": []})
    }

    struct Caso {
        _d: tempfile::TempDir,
        g: Global,
    }

    fn caso(extra_nodos: Value) -> Caso {
        let d = tempfile::tempdir().unwrap();
        let mut nodos = json!([
            {"id": "dl380", "nombre": "DL380", "tipo": "hipervisor", "ilo": true},
            {"id": "proxmox2", "nombre": "proxmox2", "tipo": "hipervisor", "apagable": true},
            {"id": "colibri", "nombre": "colibri", "tipo": "lxc", "padre": "proxmox2", "descripcion": "IA local (API 127.0.0.1:8000)"}
        ]);
        nodos.as_array_mut().unwrap().extend(extra_nodos.as_array().unwrap().iter().cloned());
        fs::write(d.path().join("topologia.json"), json!({"nodos": nodos}).to_string()).unwrap();
        let g = Global::new(d.path(), d.path(), "", "");
        let mut reps = Map::new();
        for (nombre, vmid, tipo, host) in [("unifi", 100, "qemu", "dl380"), ("colibri", 124, "lxc", "proxmox2")] {
            let mut r = reporte();
            r["proxmox"] = json!({"vms": [{"nombre": nombre, "vmid": vmid, "tipo": tipo, "macs": [], "estado": "running", "arranque": true, "cpu": 0}]});
            reps.insert(host.into(), r);
        }
        *l(&g.reportes) = reps;
        Caso { _d: d, g }
    }

    fn por_id(e: &Value) -> HashMap<String, Value> {
        e["nodos"].as_array().unwrap().iter().map(|n| (s(n, "id").to_string(), n.clone())).collect()
    }

    #[test]
    fn velocidad_real_del_enlace_junto_al_puerto() {
        let c = caso(json!([
            {"id": "sw", "nombre": "Sw", "tipo": "switch"},
            {"id": "srv", "nombre": "Srv", "tipo": "equipo", "padre": "sw", "mac": "aa:bb:cc:00:00:01"},
            {"id": "caido", "nombre": "Caido", "tipo": "equipo", "padre": "sw", "mac": "aa:bb:cc:00:00:02"}
        ]));
        l(&c.g.snmp).insert(
            "sw".into(),
            json!({"macs": {"aa:bb:cc:00:00:01": "Gi3/0/20", "aa:bb:cc:00:00:02": "Gi3/0/5"},
                   "puertos": [{"nombre": "Gi3/0/20", "up": true, "velocidad": 1000}, {"nombre": "Gi3/0/5", "up": false, "velocidad": 100}]}),
        );
        let n = por_id(&estado(&c.g, 1000.0));
        assert_eq!((&n["srv"]["enlace"], &n["srv"]["enlace_vel"]), (&json!("Gi3/0/20"), &json!(1000)));
        assert_eq!(n["caido"]["enlace_vel"], json!(0));
    }

    #[test]
    fn velocidad_puerto_sin_datos() {
        assert_eq!(velocidad_puerto(None, "Gi1/0/1"), json!(0));
        assert_eq!(velocidad_puerto(Some(&json!({"puertos": []})), "Gi1/0/1"), json!(0));
    }

    #[test]
    fn redes_en_estado_y_ausentes() {
        let c = caso(json!([]));
        assert_eq!(estado(&c.g, 1000.0)["redes"], json!([]));
        let redes = json!([{"id": "lan", "vlan": null}]);
        fs::write(c.g.datos.dir.join("redes.json"), redes.to_string()).unwrap();
        assert_eq!(estado(&c.g, 1000.0)["redes"], redes);
    }

    #[test]
    fn invitados_cuelgan_del_host_que_reporta() {
        let c = caso(json!([]));
        let n = por_id(&estado(&c.g, 1000.0));
        assert_eq!(n["dl380/vm100"]["padre"], json!("dl380"));
        assert_eq!(n["dl380/vm100"]["tipo"], json!("vm"));
        assert_eq!(n["colibri"]["padre"], json!("proxmox2"));
        assert_eq!(n["colibri"]["tipo"], json!("lxc"));
        assert_eq!(n["colibri"]["vm"]["vmid"], json!(124));
        assert_eq!(n["colibri"]["descripcion"], json!("IA local (API 127.0.0.1:8000)"));
        assert!(n["colibri"].get("web").is_none());
    }

    #[test]
    fn solo_dos_hosts_en_el_estado_y_resumen() {
        let c = caso(json!([]));
        let e = estado(&c.g, 1000.0);
        let hosts: HashSet<String> =
            e["nodos"].as_array().unwrap().iter().filter(|n| s(n, "tipo") == "hipervisor").map(|n| s(n, "id").to_string()).collect();
        assert_eq!(hosts, HashSet::from(["dl380".to_string(), "proxmox2".to_string()]));
        assert_eq!(e["resumen"]["total"], json!(4));
    }

    #[test]
    fn host_sin_invitados_y_sin_reporte() {
        let c = caso(json!([]));
        l(&c.g.reportes).clear();
        assert_eq!(estado(&c.g, 1000.0)["nodos"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn gpu_opcional_en_estado() {
        let c = caso(json!([]));
        let gpu = json!({"nombre": "RTX 3060", "util": 0, "vram_usada": 0, "vram_total": 12288, "temp": 40, "watts": 20, "limite_w": 170});
        l(&c.g.reportes)["dl380"]["gpus"] = json!([gpu]);
        let n = por_id(&estado(&c.g, 1000.0));
        assert_eq!(n["dl380"]["gpus"], json!([gpu]));
        assert!(n["proxmox2"].get("gpus").is_none());
    }

    #[test]
    fn expuesto_por_defecto_vacio_y_con_datos() {
        let c = caso(json!([]));
        assert_eq!(estado(&c.g, 1000.0)["expuesto"], json!({"entradas": []}));
        fs::write(c.g.datos.dir.join("expuesto.json"), r#"{"entradas": [{"id": "x"}]}"#).unwrap();
        assert_eq!(estado(&c.g, 1000.0)["expuesto"], json!({"entradas": [{"id": "x"}]}));
    }

    #[test]
    fn ilo_se_conserva_en_el_host_proxmox() {
        let c = caso(json!([]));
        l(&c.g.ilo).insert("dl380".into(), json!({"error": "sin respuesta"}));
        let n = por_id(&estado(&c.g, 1000.0));
        assert_eq!(n["dl380"]["ilo_datos"], json!({"error": "sin respuesta"}));
    }
    #[test]
    fn modulos_y_cookie() {
        let c = caso(json!([]));
        assert!(estado(&c.g,1000.) .get("wazuh").is_some());
        let config=json!({"secreto":"x","modulos":{"wazuh":false,"ilo":false,"scrutiny":false}});
        c.g.datos.config.guardar(&config).unwrap();
        let e=estado(&c.g,1000.);
        assert!(e.get("wazuh").is_none());
        assert!(por_id(&e)["dl380"].get("ilo_datos").is_none());
        use crate::gestion::*;
        let u=usuarios(&config).remove(0);
        let raw=format!("infra_sesion={}",cookie(&config,&u,2000));
        assert_eq!(identidad(&c.g,Some(&raw),1000.).unwrap()["rol"],"admin");
        assert!(identidad(&c.g,Some(&raw),2000.).is_none());
        assert!(identidad(&c.g,Some(&format!("infra_sesion={}",crate::sesion::firmar("x",2000))),1000.).is_none());
    }
}
