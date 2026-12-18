# Alta de una PYME

## Preparar el paquete

Compila en Debian 12 o en un entorno compatible con la arquitectura y glibc del destino. Desde la raíz del proyecto, con Rust y Cargo instalados, genera un paquete sin datos privados ni la foto de casa.

```bash
(cd panel-rs && cargo build --locked --release)
tar czf /tmp/infra-cliente.tar.gz servicio/instalar.sh servicio/plantilla servicio/infra-panel.service \
  panel-rs/target/release/infra-panel panel/web/*.{js,html,css,png} panel/web/fondos/fondo-*.webp
```

En una LXC o VM Debian 12/13 nueva con systemd, extrae el paquete. Ajusta la IP del router en `servicio/plantilla/topologia.json` antes de arrancar. Como root ejecuta `bash servicio/instalar.sh`. Introduce usuario y clave de administración. El instalador rechaza instalaciones existentes. Si la LXC impide modificar ping_group_range, habilita desde el hipervisor el grupo de panel en el espacio de red del contenedor.

Comprueba `systemctl status infra-panel` y `journalctl -u infra-panel`. Limita el puerto 8095 a la LAN del cliente en el cortafuegos. El panel escucha por HTTP. Usa HTTPS en un proxy interno para proteger credenciales en tránsito. No abras puertos a Internet.

## Inventario y agentes

Los datos están en `/opt/infra-panel/datos`, propiedad de panel, modo 0700. Conserva propietario y permisos al editar. Guarda copias privadas del directorio con el servicio parado, incluidos configuración, tokens y SQLite.

1. En topologia.json añade nodos con id único, nombre, tipo, ip y padre. Para monitorizar con agente añade `"agente":true`. El id debe coincidir con el alias SSH del equipo. Las comprobaciones de servicios se definen en servicios.json, con una lista grupos que contiene nombre y servicios con id, nombre, host y url.
2. En la estación de gestión compila el agente con `cd agente-rs && cargo build --release --target x86_64-unknown-linux-musl`. El script existente alta.sh usa el alias SSH literal **panel** para registrar tokens. Usa una cuenta o configuración SSH aislada del cliente y verifica que ese alias apunta al panel del cliente con permisos de root. Cambiar PANEL solo cambia la URL de envío. El script existente usa python3 en el destino para registrar el token.
3. Desde la raíz ejecuta `PANEL=http://IP_DEL_CLIENTE:8095 ./alta.sh ALIAS` por equipo Linux. Comprueba en Equipos que llegan datos. No uses los valores por defecto de casa.
4. En Ajustes crea lectores y operadores. Para cambiar el rol introduce el nombre existente y deja la clave vacía para conservarla. Mantén al menos un admin. Un operador puede reconocer las incidencias abiertas del equipo. El histórico se actualiza cada minuto tras 90 segundos de arranque. La auditoría está en historia.sqlite, tabla auditoria.

## Correo e informes

Configura en Ajustes el servidor, puerto, STARTTLS o TLS directo, usuario, contraseña, remitente, destinos separados por comas por gravedad y URL interna completa con barra final. Guarda y envía una prueba antes de activar los avisos. Revisa la zona horaria del sistema. Con el módulo activo, el día 1 a las 08:00 locales se encola el informe del mes anterior. Los destinatarios de las gravedades incluidas reciben el mensaje agrupado en copia oculta. Al agotar el límite horario, el resumen espera al siguiente hueco. Los reintentos aumentan de un minuto a una hora.

Abre `#informe?mes=2026-12` para diciembre de 2026. La disponibilidad cuenta muestras positivas sobre las recogidas. Se conserva el último detalle mensual de discos y actualizaciones. Para meses anteriores a la instalación solo se aprovechan las muestras conservadas de ping y servicios. La duración de cada incidencia se recorta al mes consultado.

## Marca y módulos

En config.json conserva secreto, usuarios y módulos. Cambia marca.nombre y marca.logo (logo.png o logo.svg en datos, hasta 1 MiB, SVG que comience por la etiqueta svg). Elige fondo oscuro o nd2-1 a nd2-4. Las URL opcionales son unifi_url, scrutiny_url, seguridad_url y wazuh_url. Define las del cliente antes de activar las integraciones y reinicia infra-panel tras cambios manuales. Omitir un módulo lo activa salvo correo. Las instalaciones antiguas admiten admin con la clave previa y acceso directo a #ajustes y #informe sin añadir enlaces al menú de casa.

## Demo para Claude

Usa otra carpeta, otra unidad, otra base de datos y PUERTO=8096. No ejecutes instalar.sh sobre el servidor de casa. Copia servicio/demo a un directorio privado de datos de la demo. Los ocho equipos usan IP reservadas de documentación sin sondeos. Para generar el secreto y las dos cuentas desde la raíz, ejecuta como usuario de la demo con DATOS apuntando a esa copia y permisos 0700.

```bash
umask 077
read -rsp 'Clave admin ' admin; echo
read -rsp 'Clave lector ' lector; echo
printf '%s\n' "$admin" "$lector" | DATOS="${DATOS:?}" panel-rs/target/release/infra-panel --preparar admin
unset admin lector
```

Configura WEB con la ruta absoluta de la copia de la web y DATOS con la copia preparada. Arranca la unidad independiente con el binario sin argumentos. Comprueba ambos roles y las capturas antes de entregar a Nelson.

## Demo con infraestructura ficticia

`servicio/demo/` describe «Ejemplo S.L.» (19 equipos). El binario `demo-simulador` (panel-rs/src/bin) envía cada 30 s
informes de agente ficticios según `simulador.json`, con los tokens de `agentes.json` de la demo. Unidad
`infra-panel-demo-simulador` en la LXC panel. Los equipos sin agente usan `ping_ip: 127.0.0.1` para «responder».
**Nunca** se instala en un cliente.
