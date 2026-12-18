use crate::{gestion::activo, global::Global, historia, py::s};
use lettre::{
    Message, SmtpTransport, Transport, message::header::ContentType,
    transport::smtp::authentication::Credentials,
};
use rusqlite::{Connection, OptionalExtension, Result, params};
use serde_json::{Value, json};

fn encolar(db: &Connection, t: i64, h: &str, k: &str, a: Value) -> Result<()> {
    let n=db.execute("update cola set contenido=json_insert(contenido,'$[#]',json(?)) where host=? and tipo=? and inicio>? and enviado is null and intentos=0",params![a.to_string(),h,k,t-60])?;
    if n == 0 {
        db.execute(
            "insert into cola(host,tipo,inicio,proximo,contenido) values(?,?,?,?,?)",
            params![h, k, t, t + 60, json!([a]).to_string()],
        )?;
    }
    Ok(())
}

pub fn registrar(db: &mut Connection, e: &Value, c: &Value, t: i64) -> Result<()> {
    let tx = db.transaction()?;
    let mes: String = tx.query_row(
        "select strftime('%Y-%m',?,'unixepoch','localtime')",
        [t],
        |r| r.get(0),
    )?;
    let muestra = |tipo: &str, id: &str, ok: bool, d: Value| -> Result<()> {
        tx.execute("insert into mensual values(?,?,?,?,1,?) on conflict(mes,tipo,id) do update set ok=ok+excluded.ok,total=total+1,detalle=coalesce(excluded.detalle,detalle)",params![mes,tipo,id,ok,(!d.is_null()).then(||d.to_string())])?;
        Ok(())
    };
    let mut anteriores = tx
        .prepare("select host,nivel,texto from incidencias where fin is null")?
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<std::collections::HashSet<_>>>()?;
    for n in e["nodos"].as_array().into_iter().flatten() {
        if crate::estado::VIRTUALES.contains(&s(n, "tipo")) {
            continue;
        }
        let id = s(n, "id");
        let r = &n["reporte"];
        let discos: Vec<_> = r["discos"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|d| {
                let p = 100. * d["usado"].as_f64()? / d["total"].as_f64()?;
                (p.is_finite() && p > 80.).then(|| format!("{} {:.1}%", s(d, "punto"), p))
            })
            .collect();
        let d = if r.is_null() {
            Value::Null
        } else {
            json!({"actualizaciones":r["actualizaciones"],"discos":discos,"wazuh":e["wazuh"]["vulns"][id]})
        };
        muestra("Equipo", id, n["online"] == true, d)?;
        for a in n["alertas"].as_array().into_iter().flatten() {
            let nivel = s(a, "nivel");
            let texto = s(a, "texto");
            if !anteriores.remove(&(id.into(), nivel.into(), texto.into())) {
                tx.execute(
                    "insert into incidencias(host,nivel,texto,inicio) values(?,?,?,?)",
                    params![id, nivel, texto, t],
                )?;
                if activo(c, "correo") {
                    encolar(&tx, t, id, "Nuevas", a.clone())?
                }
            }
        }
    }
    for (h, n, x) in anteriores {
        tx.execute(
            "update incidencias set fin=? where host=? and nivel=? and texto=? and fin is null",
            params![t, h, n, x],
        )?;
        if activo(c, "correo") {
            encolar(&tx, t, &h, "Resueltas", json!({"nivel":n,"texto":x}))?
        }
    }
    for sv in e["servicios"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g["servicios"].as_array().into_iter().flatten())
    {
        if let Some(ok) = sv["estado"]["ok"].as_bool() {
            muestra("Servicio", s(sv, "id"), ok, Value::Null)?
        }
    }
    tx.commit()
}
pub fn informe(db: &Connection, mes: &str, wazuh: bool) -> Result<Value> {
    let filas=db.prepare("select tipo,id,round(100.0*ok/total,2),detalle from mensual where mes=? order by tipo,id")?.query_map([mes],|r|{
let mut d:Value=serde_json::from_str(&r.get::<_,Option<String>>(3)?.unwrap_or_default()).unwrap_or_default();
if !wazuh && let Some(o)=d.as_object_mut(){o.remove("wazuh");}
Ok(json!([r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,f64>(2)?,d]))
})?.collect::<Result<Vec<_>>>()?;
    let inc=db.prepare("with limites as (select unixepoch(?1||'-01','utc') a,unixepoch(?1||'-01','+1 month','utc') b)
select host,texto,datetime(inicio,'unixepoch','localtime'),min(ifnull(fin,unixepoch()),b)-max(inicio,a),reconocida from incidencias,limites where inicio<b and ifnull(fin,unixepoch())>a order by inicio")?.query_map([mes],|r|Ok(json!([r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,i64>(3)?,r.get::<_,Option<String>>(4)?])))?.collect::<Result<Vec<_>>>()?;
    Ok(json!({"filas":filas,"incidencias":inc}))
}
type Error = Box<dyn std::error::Error>;
fn enviar(c: &Value, titulo: &str, html: &str, niveles: &[&str]) -> std::result::Result<(), Error> {
    let mut msg = Message::builder()
        .from(s(c, "remitente").parse()?)
        .subject(titulo);
    let mut destinos = std::collections::BTreeSet::new();
    for nivel in niveles {
        for a in s(&c["destinos"], nivel)
            .split(',')
            .map(str::trim)
            .filter(|x| !x.is_empty())
        {
            destinos.insert(a);
        }
    }
    if destinos.is_empty() {
        return Err("Sin destinatarios".into());
    }
    for a in destinos {
        msg = msg.bcc(a.parse()?)
    }
    let msg = msg.header(ContentType::TEXT_HTML).body(html.to_owned())?;
    let host = s(c, "host");
    let mut smtp = if c["tls"] == true {
        SmtpTransport::relay(host)?
    } else {
        SmtpTransport::starttls_relay(host)?
    };
    if let Some(p) = c["puerto"].as_u64() {
        smtp = smtp.port(p.try_into()?)
    }
    if !s(c, "usuario").is_empty() {
        smtp = smtp.credentials(Credentials::new(
            s(c, "usuario").into(),
            s(c, "clave").into(),
        ))
    }
    smtp.build().send(&msg)?;
    Ok(())
}
const TODOS: [&str; 3] = ["aviso", "critico", "info"];
pub fn prueba(c: &Value) -> std::result::Result<(), String> {
    enviar(
        c,
        "Prueba de infra-panel",
        "<p>Correo configurado</p>",
        &TODOS,
    )
    .map_err(|e| e.to_string())
}
fn esc(x: &str) -> String {
    x.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn pendientes(db: &Connection, t: i64, max: i64) -> Result<Vec<i64>> {
    let usados: i64 = db.query_row(
        "select count(distinct enviado) from cola where enviado>?",
        [t - 3600],
        |r| r.get(0),
    )?;
    if usados >= max {
        db.execute("update cola set contenido=json_set(contenido,'$[0].tipo',tipo),tipo='Resumen' where enviado is null and proximo<=? and tipo not in ('Informe','Resumen')",[t])?;
        return Ok(vec![]);
    }
    let Some((id, k)) = db
        .query_row(
            "select id,tipo from cola where enviado is null and proximo<=? order by id limit 1",
            [t],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
    else {
        return Ok(vec![]);
    };
    if k != "Resumen" {
        return Ok(vec![id]);
    }
    db.prepare("select id from cola where tipo='Resumen' and enviado is null and proximo<=?")?
        .query_map([t], |r| r.get(0))?
        .collect()
}
fn cerrar(db: &Connection, id: i64, t: i64, ok: bool) -> Result<()> {
    db.execute("update cola set enviado=?,intentos=intentos+1,proximo=?+min(3600,60<<min(intentos,6)) where id=?",params![ok.then_some(t),t,id])?;
    Ok(())
}
fn paso(db: &Connection, c: &Value, t: i64) -> Result<()> {
    let mail = &c["correo"];
    if let Some(m)=db.query_row("select strftime('%Y-%m','now','localtime','start of month','-1 month') where strftime('%d%H','now','localtime') between '0108' and '0123'",[],|r|r.get::<_,String>(0)).optional()?{
db.execute("insert into cola(host,tipo,inicio,proximo,contenido) select ?1,'Informe',?2,?2,'[]' where not exists(select 1 from cola where host=?1 and tipo='Informe')",params![m,t])?;
}
    let ids = pendientes(db, t, mail["tope"].as_i64().unwrap_or(20).max(1))?;
    if ids.is_empty() {
        return Ok(());
    }
    let mut html = String::new();
    let mut niveles = vec![];
    let mut titulo = String::new();
    for id in &ids {
        let (h, k, v) = db.query_row(
            "select host,tipo,contenido from cola where id=?",
            [id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )?;
        titulo = if k == "Resumen" {
            k.clone()
        } else {
            format!("{k} · {h}")
        };
        if k == "Informe" {
            let d = informe(db, &h, activo(c, "wazuh"))?;
            html = format!(
                "<h2>Informe {h}</h2><p>{} incidencias</p><a href=\"{}#informe?mes={h}\">Abrir informe</a>",
                d["incidencias"].as_array().unwrap().len(),
                esc(s(mail, "url"))
            );
            for f in d["filas"].as_array().unwrap() {
                html += &format!("<p>{} · {}%</p>", esc(f[1].as_str().unwrap_or("")), f[2]);
            }
            niveles.extend(TODOS.map(String::from));
        } else {
            let eventos = serde_json::from_str::<Vec<Value>>(&v).unwrap_or_default();
            let tipo = eventos
                .first()
                .and_then(|a| a["tipo"].as_str())
                .unwrap_or(&k);
            html += &format!("<h3>{} · {}</h3>", esc(&h), esc(tipo));
            for a in eventos {
                niveles.push(s(&a, "nivel").to_string());
                html += &format!("<p>{}</p>", esc(s(&a, "texto")));
            }
        }
    }
    let r = enviar(
        mail,
        &titulo,
        &html,
        &niveles.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    if let Err(e) = &r {
        eprintln!("SMTP {e}")
    }
    let tx = db.unchecked_transaction()?;
    for id in ids {
        cerrar(&tx, id, t, r.is_ok())?
    }
    tx.commit()
}
pub fn arrancar(g: &Global) {
    static ACTIVO: std::sync::Mutex<bool> = std::sync::Mutex::new(false);
    let mut activo_hilo = ACTIVO.lock().unwrap();
    if *activo_hilo || !activo(&g.datos.config.get(), "correo") {
        return;
    }
    *activo_hilo = true;
    let datos = crate::ficheros::Datos::new(&g.datos.dir);
    std::thread::spawn(move || {
        loop {
            let c = datos.config.get();
            if activo(&c, "correo") {
                let t = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64;
                if let Err(e) = historia::abrir(&datos.dir).and_then(|db| paso(&db, &c, t)) {
                    eprintln!("cola {e}")
                }
            } else {
                let mut running = ACTIVO.lock().unwrap();
                if !activo(&datos.config.get(), "correo") {
                    *running = false;
                    return;
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    });
}
#[test]
fn agrupacion_reintento_tope_informe() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let mut db = historia::abrir(dir.path())?;
    let c = json!({"modulos":{"correo":true}});
    let mut e = json!({"nodos":[{"id":"pc","online":true,"alertas":[{"nivel":"aviso","texto":"A"},{"nivel":"critico","texto":"B"}],"reporte":{"discos":[{"total":10,"usado":9}]}}],"servicios":[{"servicios":[{"id":"web","estado":{"ok":false}}]}]});
    let t = 1705000000;
    registrar(&mut db, &e, &c, t)?;
    assert_eq!(pendientes(&db, t + 60, 1)?, vec![1]);
    assert_eq!(
        db.query_row("select json_array_length(contenido) from cola", [], |r| r
            .get::<_, i64>(
            0
        ))?,
        2
    );
    cerrar(&db, 1, t + 60, false)?;
    assert!(pendientes(&db, t + 61, 1)?.is_empty());
    assert_eq!(pendientes(&db, t + 120, 1)?, vec![1]);
    cerrar(&db, 1, t + 120, true)?;
    e["nodos"][0]["alertas"] = json!([]);
    registrar(&mut db, &e, &c, t + 150)?;
    assert!(pendientes(&db, t + 220, 1)?.is_empty());
    assert_eq!(pendientes(&db, t + 3800, 1)?, vec![2]);
    let d = informe(&db, "2024-01", false)?;
    assert_eq!(d["incidencias"][0][3], 150);
    assert_eq!(d["filas"][0][2], 100.);
    assert_eq!(d["filas"][1][2], 0.);
    assert_eq!(d["filas"][0][3]["discos"][0], " 90.0%");
    Ok(())
}
