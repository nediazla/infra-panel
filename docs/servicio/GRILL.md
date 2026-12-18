# GRILL: infra-panel como servicio gestionado (2026-12-18)

**1. ¿Producto o servicio?**
Servicio gestionado de nd2tech: nosotros instalamos y mantenemos el panel de cada cliente. Fuente: Nelson, 2026-12-18 (tras aparcar infra-monitor).

**2. ¿Desde dónde lo ve el cliente?**
Solo desde su red. Nada expuesto a Internet. Fuente: Nelson, 2026-12-18.

**3. ¿Un código para todos o una copia por cliente?**
Un solo código. Cada instalación decide en `datos/config.json` qué módulos usa. Si un módulo no aparece en la configuración, está **activado**, así el panel de casa sigue igual sin tocarle los datos. Fuente: `panel-rs/src/ficheros.rs:99` (config.json ya existe con secreto, sal y clave). Principio de Magnitude: cada responsabilidad con un solo dueño.

**4. ¿Qué es propio de casa y pasa a ser módulo?**
- Backend: `UNIFI_URL` (`panel-rs/src/unifi.rs:9`) y las URL por defecto de Wazuh y Scrutiny (`main.rs:38-39`).
- Web: COMANDOS_LAB/HOST, PROCEDIMIENTOS (clases), HOSTS_DOCKER «work», TRABAJOS (render Wan) de «¿Dónde cabe?» y EN_TABLET (`panel/web/app.js`).
- La foto de fondo de AMD incrustada en `estilo-cristal.css`. No es nuestra: a los clientes no se les entrega.

Fuente: grep del repo, 2026-12-18.

**5. ¿Usuarios?**
Hoy hay una única clave. Hacen falta roles: `admin` (nd2tech) y `lector` (cliente). **SUPOSICIÓN:** también `operador` (el cliente reconoce alertas). La clave única actual pasa a ser el usuario `admin`, así la de casa sigue entrando igual.

**6. ¿Avisos por correo?**
Sí, con el SMTP del cliente o el nuestro. **SUPOSICIÓN:** crate `lettre` (dependencia nueva, justificada). Agrupados por equipo cada 60 s, con tope por hora. Es la lección de infra-monitor: sin esto se disparan avalanchas de correos.

**7. ¿Informe mensual?**
**SUPOSICIÓN:** página HTML imprimible (`#informe?mes=AAAA-MM`) que el navegador guarda como PDF, más un correo el día 1 con el resumen. Así no hace falta una librería de PDF. Contenido: disponibilidad por equipo, incidencias, actualizaciones y parches, y uso de discos.

**8. ¿Marca?**
Nombre y logo del cliente desde la configuración, junto a «Gestionado por nd2tech». Fondo: uno de nuestros fondos propios (Flux schnell, Apache-2.0, en `~/infra-monitor/web/fondos/`) o solo oscuro.

**9. ¿Instalación?**
`servicio/instalar.sh` sobre Debian 12/13 (LXC o VM del cliente): binario, web, unidad systemd y `datos/` desde una plantilla con los módulos del cliente. Agentes con el `alta.sh` que ya existe.

**10. ¿Soporte remoto?**
**SUPOSICIÓN, para más adelante:** WireGuard saliente desde el servidor del cliente hasta nuestro VPS. No abre puertos en el cliente y queda fuera de esta fase.

**11. ¿Cómo se prueba sin tocar producción?**
`cargo test`, `node test_web.cjs`, y una **segunda instancia de demostración** en la LXC panel: puerto 8096, `datos-demo/` aparte, con los módulos de casa desactivados. El panel de casa (8095) no se toca hasta que Nelson lo vea.

**12. ¿Hecho?**
Ver el criterio en SPEC.md.
