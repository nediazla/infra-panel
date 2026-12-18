# SPEC: infra-panel como servicio gestionado, fase 1

Rama `servicio` de `~/infra-panel`. Preguntas, respuestas y fuentes en `GRILL.md`. Encargo para `encargo-codex ~/infra-panel docs/servicio/SPEC.md`.

## Objetivo
Que el mismo infra-panel se pueda instalar en la red de un cliente (PYME), con sus módulos, sus usuarios, su marca, avisos por correo e informe mensual, **sin cambiar en nada el panel de casa**.

## Alcance
1. **Módulos** en `datos/config.json` → `"modulos": {"ilo","unifi","scrutiny","wazuh","seguridad","lab","docker_host","donde_cabe","tablet"}`.
   - Si una clave no aparece, ese módulo está **activado** (compatibilidad con casa).
   - Un módulo desactivado no arranca su bucle en el servidor, no sale en el JSON de `estado()` y su pestaña o sección no aparece en la web.
   - Las URL fijas (`UNIFI_URL` y las de Wazuh, seguridad y Scrutiny) pasan a `config.json`; los valores de ahora quedan como predeterminados.
   - En la web, COMANDOS_LAB/HOST, PROCEDIMIENTOS, HOSTS_DOCKER y TRABAJOS solo se muestran con su módulo activo.
2. **Usuarios y roles** en `config.json` → `"usuarios": [{nombre, rol, sal, clave}]`, con scrypt como ahora.
   - Roles: `admin` (todo), `operador` (ver y reconocer alertas) y `lector` (solo ver).
   - La cookie firmada lleva usuario y rol. Las cookies antiguas dejan de valer, así que toca volver a entrar.
   - Si solo existe la `clave` antigua, cuenta como usuario `admin`.
   - Login con usuario y clave; si se deja el usuario vacío, se toma «admin».
   - Gestión de usuarios en una vista «Ajustes» (solo admin).
   - Límite de 5 intentos de login por IP cada 5 min.
   - Registro de auditoría (`auditoria` en sqlite: quién, qué, cuándo).
3. **Avisos por correo** (`lettre`, STARTTLS/TLS) a partir de las alertas que ya calcula el panel.
   - Se configuran en Ajustes: SMTP, destinatarios por gravedad, «Enviar prueba».
   - Alertas nuevas del mismo equipo en 60 s → un solo correo, y lo mismo con las resueltas.
   - Tope de 20 correos por hora, configurable; por encima, un resumen.
   - Cola persistente en sqlite con reintentos.
   - Módulo `correo` desactivado por defecto: en casa no cambia nada.
4. **Informe mensual**: vista imprimible `#informe?mes=AAAA-MM` (CSS `@media print`, A4) con:
   - disponibilidad por equipo y servicio (del histórico sqlite);
   - incidencias con duración;
   - actualizaciones pendientes y parches (Wazuh, si el módulo está activo);
   - discos al >80 %.

   Si el correo está activo, el día 1 a las 08:00 se envía el resumen en HTML con un enlace al informe.
5. **Marca**: `config.json` → `"marca": {"nombre","logo"}`, con el logo en `datos/logo.png|svg` (validado por la firma de los bytes, 1 MB como máximo).
   - La cabecera muestra el logo y el nombre del cliente, y en el pie «Gestionado por nd2tech».
   - `"fondo"`: `"casa"` (la foto actual, solo para nosotros), `"nd2-1"`…`"nd2-4"` (copiar `~/infra-monitor/web/fondos/fondo-*.webp` a `panel/web/fondos/`) o `"oscuro"`.
   - Sacar la foto base64 de `estilo-cristal.css` a un fichero aparte que solo se sirve con `"fondo": "casa"`.
6. **Instalador** `servicio/instalar.sh`, para Debian 12/13 como root en una LXC o VM del cliente:
   - crea el usuario `panel` y `/opt/infra-panel`;
   - instala el binario y la web, `servicio/infra-panel.service` y `sysctl ping_group_range`;
   - crea `datos/` desde `servicio/plantilla/` (config con módulos de cliente: todo lo de casa desactivado; topologia.json mínimo con el router);
   - pide el usuario admin.

   También `servicio/LEEME.md`, con los pasos para dar de alta un cliente: instalar, `alta.sh` de agentes, topología, SMTP y marca.
7. **Instancia de demostración** para Nelson: `servicio/demo/` (datos de ejemplo de una PYME ficticia «Ejemplo S.L.», con 1 router, 1 switch, 1 servidor y 5 PC; módulos de cliente; un usuario lector y otro admin). Claude la monta en la LXC panel en el **puerto 8096**.

## Fuera de alcance
- Acceso por Internet (Nelson: solo desde la red del cliente). Soporte por WireGuard: fase posterior.
- Facturación, licencias, multi-cliente en una misma instalación.
- Cambiar el aspecto o el comportamiento del panel de casa. Con la `datos/` real, todo debe verse y funcionar **igual que ahora**.
- Tocar producción (LXC panel :8095), los hosts o `~/infra-monitor` (de allí solo se copian los fondos). Sin push.

## Criterio de hecho
- `cd panel && node test_web.cjs && node test_expuesto_web.cjs` en verde.
- `cd panel-rs && cargo test -q --release` en verde, con tests nuevos de:
  - módulo ausente = activado y desactivado = fuera de `estado()`;
  - roles (un lector no cambia ajustes, un operador reconoce);
  - la clave antigua entra como admin;
  - límite de login;
  - agrupación y tope de correos;
  - cola con reintento;
  - logo con firma mala = rechazo;
  - datos del informe.
- `python3 panel/test_http.py rs panel-rs/target/release/infra-panel` en verde.
- **Comparación con casa:** arrancar el binario nuevo con una copia de `datos-ejemplo/` sin `modulos` y comparar `GET /api/estado` con el binario de `main` → mismas claves.
- `bash -n servicio/instalar.sh`.
- Sin secretos en git.
- Anotar en `.encargo-NOTES.md`. Commits pequeños en la rama `servicio`.
- Las capturas y la instancia demo :8096 las hace Claude. Codex no lanza Chromium.

## SUPOSICIONES
1. Rol `operador` además de admin y lector.
2. `lettre` como dependencia nueva.
3. Informe en HTML imprimible, no PDF generado.
4. Soporte remoto por WireGuard saliente, en una fase posterior.
5. Demo en la LXC panel :8096.
