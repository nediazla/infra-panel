# AGENTS.md — agente-rs (agente push)

- Corre en ~23 hosts como root, con CPUQuota 25 % y MemoryMax 400M (los hijos, como pvesh, cuentan en el cgroup).
  Tiene que seguir siendo ligero: nada de dependencias pesadas ni puertos abiertos (solo PUSH a `/api/reporte`).
- Compilar: `cargo build --release --target x86_64-unknown-linux-musl`. `alta.sh` lo valida con `--una-vez`.
- En Proxmox, leer `/etc/pve/nodes/<nodo>/{qemu-server,lxc}/<id>.conf` (`qm/pct config` tardaban 36 s).
- Instalar en los hosts es producción: solo Claude, con permiso de Nelson.
