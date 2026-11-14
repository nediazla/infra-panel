#!/usr/bin/env python3
"""Exportación local SVG/PNG. Solo biblioteca estándar; PNG requiere rsvg-convert."""
import argparse
import ipaddress
import json
import re
import shutil
import subprocess
import sys
import textwrap
from pathlib import Path
import xml.etree.ElementTree as ET

NS = 'http://www.w3.org/2000/svg'
ET.register_namespace('', NS)


def redactar(valor):
    """Sanea recursivamente antes del layout; nunca serializa campos sensibles."""
    if isinstance(valor, dict):
        return {k: ('[oculto]' if re.search(r'ssh|web|mac|serial|serie|ssid|snmp|token|password|clave', k, re.I)
                    else redactar(v)) for k, v in valor.items()}
    if isinstance(valor, list):
        return [redactar(v) for v in valor]
    if not isinstance(valor, str):
        return valor
    valor = re.sub(r'(?i)(?:[\w-]+\.)*nd2tech\.com', 'example.com', valor)
    valor = re.sub(r'(?i)(?:[0-9a-f]{2}[:-]){5}[0-9a-f]{2}', '[MAC oculta]', valor)
    valor = re.sub(r'(?i)\b(?:ssid|serial|serie)\s*[:=]\s*\S+', '[oculto]', valor)
    def ip(m):
        try:
            direccion = ipaddress.ip_address(m[0])
            privadas = ('10.0.0.0/8', '172.16.0.0/12', '192.168.0.0/16', 'fc00::/7')
            return m[0] if any(direccion in ipaddress.ip_network(r) for r in privadas
                               if direccion.version == ipaddress.ip_network(r).version) else '[IP pública]'
        except ValueError:
            return m[0]
    return re.sub(r'(?<![\w:])(?:\d{1,3}\.){3}\d{1,3}(?!\w)|(?<![\w:])(?:[0-9a-fA-F]{0,4}:){2,}[0-9a-fA-F:]+', ip, valor)


def velocidad(enlace):
    v = enlace.get('velocidad_mbps')
    if type(v) is not int or v <= 0:
        return 1, '#89929e', '1G'
    grosor, color = ((1.5, '#64748b') if v <= 100 else (2.5, '#0284c7') if v <= 1000
                     else (4, '#059669') if v <= 2500 else (6, '#9333ea'))
    return grosor, color, f'{v / 1000:g}G' if v >= 1000 else f'{v}M'


def comprobar(cajas, textos):
    errores = []
    for i, (nombre, x, y, w, h) in enumerate(cajas):
        for otro, a, b, c, d in cajas[i + 1:]:
            if x < a + c and a < x + w and y < b + d and b < y + h:
                errores.append(f'Solape: {nombre} / {otro}')
    for nombre, x, y, ancho, alto, caja in textos:
        _, a, b, w, h = caja
        if x < a or y - alto < b or x + ancho > a + w or y > b + h:
            errores.append(f'Texto fuera de caja: {nombre}')
    return errores


def generar(topo, redes=None):
    nodos = topo.get('nodos', [])
    por_id = {n['id']: n for n in nodos}
    if len(por_id) != len(nodos):
        raise ValueError('IDs duplicados')
    niveles = {}
    def nivel(id_, camino=()):
        if id_ in camino:
            raise ValueError('Ciclo de padres')
        if id_ not in niveles:
            padre = por_id[id_].get('padre')
            if padre and padre not in por_id:
                raise ValueError('Padre inexistente')
            niveles[id_] = nivel(padre, camino + (id_,)) + 1 if padre else 0
        return niveles[id_]
    for id_ in por_id:
        nivel(id_)
    lineas = {}
    for n in nodos:
        lineas[n['id']] = [linea for campo in ('nombre', 'tipo', 'ip', 'so')
                            for linea in textwrap.wrap(str(n.get(campo) or '—'), 34)]
    alto = max([len(v) * 20 + 28 for v in lineas.values()] + [100])
    ancho = max(800, (max(niveles.values(), default=0) + 1) * 400 + 80)
    posiciones, bandas = {}, []
    y = 70
    for grupo in sorted({n.get('grupo') or 'Infraestructura' for n in nodos}):
        miembros = [n for n in nodos if (n.get('grupo') or 'Infraestructura') == grupo]
        columnas = {}
        for n in miembros:
            columnas.setdefault(niveles[n['id']], []).append(n)
        inicio = y
        for profundidad, lista in columnas.items():
            for fila, n in enumerate(lista):
                posiciones[n['id']] = (n['id'], 40 + profundidad * 400, y + 40 + fila * (alto + 60), 340, alto)
        y += 70 + max(map(len, columnas.values())) * (alto + 60)
        bandas.append((grupo, inicio, y - inicio - 15))
    root = ET.Element(f'{{{NS}}}svg', {'width': str(ancho), 'height': '1'})
    def elemento(tag, **attrs):
        return ET.SubElement(root, f'{{{NS}}}{tag}', {k.replace('_', '-'): str(v) for k, v in attrs.items()})
    cajas, textos = [], []
    def texto(contenido, x, y, caja=None):
        el = elemento('text', x=x, y=y, font_family='monospace', font_size=14, fill='#172033')
        el.text = str(contenido)
        if caja is None:
            caja = ('lienzo', 0, 0, ancho, 10**9)
        if caja:
            textos.append((str(contenido), x, y, len(str(contenido)) * 9, 16, caja))
    elemento('rect', width='100%', height='100%', fill='#f5f7fb')
    texto('Topología de red', 40, 35)
    for grupo, inicio, h in bandas:
        elemento('rect', x=20, y=inicio, width=ancho-40, height=h, rx=12, fill='#e4eaf2')
        texto(grupo[:80], 40, inicio+24)
    enlaces = list(topo.get('enlaces', []))
    pares = {frozenset((e['a'], e['b'])) for e in enlaces}
    for n in nodos:
        if n.get('padre') and frozenset((n['id'], n['padre'])) not in pares:
            enlaces.append({'a': n['padre'], 'b': n['id'], 'punteado': n.get('punteado'), 'tipo': str(n.get('tipo', '')) + ' ' + str(n.get('enlace', ''))})
    etiquetas_por_destino = {}
    for e in enlaces:
        if e['a'] not in posiciones or e['b'] not in posiciones:
            raise ValueError('Enlace con extremo inexistente')
        _, x, a, w, h = posiciones[e['a']]
        _, z, b, _, _ = posiciones[e['b']]
        grosor, color, etiqueta = velocidad(e)
        punteado = e.get('punteado') or re.search(r'wifi|wi-fi|inal[aá]mbr', str(e), re.I)
        elemento('path', d=f'M {x+w} {a+h/2} C {x+w+30} {a+h/2}, {z-30} {b+h/2}, {z} {b+h/2}',
                 stroke=color, stroke_width=grosor, fill='none', stroke_dasharray='5 5' if punteado else 'none')
        # Una etiqueta por enlace, junto al destino, en el margen entre columnas.
        indice = etiquetas_por_destino.get(e['b'], 0)
        etiquetas_por_destino[e['b']] = indice + 1
        caja_etiqueta = (f'enlace-{len(cajas)}', z-56, b+indice*20, 52, 20)
        cajas.append(caja_etiqueta)
        texto(etiqueta, z-54, b+16+indice*20, caja_etiqueta)
        ET.SubElement(root[-2], f'{{{NS}}}title').text = str(e.get('etiqueta') or e.get('tipo') or '')
    for n in nodos:
        caja = posiciones[n['id']]
        _, x, a, w, h = caja
        cajas.append(caja)
        elemento('rect', x=x, y=a, width=w, height=h, rx=8, fill='white', stroke='#66758b')
        for i, linea in enumerate(lineas[n['id']]):
            texto(linea, x+14, a+24+i*20, caja)
    y += 25
    texto('Velocidad: 100M · 1G · 2.5G · 10G (grosor/color crecientes)', 40, y)
    texto('Gris fino: 1G sin dato · Punteado: inalámbrico o declarado', 40, y+24)
    for i, v in enumerate((100, 1000, 2500, 10000)):
        grosor, color, etiqueta = velocidad({'velocidad_mbps': v})
        x = 40 + i * 165
        elemento('line', x1=x, y1=y+44, x2=x+40, y2=y+44, stroke=color, stroke_width=grosor)
        texto(etiqueta, x+50, y+49)
    y += 85
    if redes is not None:
        texto('Redes', 40, y)
        y += 20
        campos = ['nombre', 'cidr', 'vlan', 'puerta', 'dhcp', 'uso', 'acceso']
        titulos = ['Red', 'CIDR', 'VLAN', 'Puerta', 'DHCP', 'Uso', 'Acceso desde casa']
        anchos = [180, 180, 70, 180, 220, 310, 310]
        ancho = max(ancho, sum(anchos)+80)
        for numero, red in enumerate([dict(zip(campos, titulos))] + redes):
            celdas = [textwrap.wrap(str(red.get(c) if red.get(c) is not None else '—'), (w-24)//9) or ['—'] for c, w in zip(campos, anchos)]
            h = max(map(len, celdas))*20+20
            x = 40
            for c, w, ls in zip(campos, anchos, celdas):
                caja = (f'red-{numero}-{c}', x, y, w, h)
                cajas.append(caja)
                elemento('rect', x=x, y=y, width=w, height=h, fill='white', stroke='#9ca9ba')
                for i, linea in enumerate(ls):
                    texto(linea, x+12, y+24+i*20, caja)
                x += w
            y += h
    root.set('width', str(ancho))
    root.set('height', str(y+40))
    root.set('viewBox', f'0 0 {ancho} {y+40}')
    textos = [(n, x, a, w, h, ('lienzo', 0, 0, ancho, y+40) if c[0] == 'lienzo' else c)
              for n, x, a, w, h, c in textos]
    return root, cajas, textos, bandas


def exportar(topo, redes, salida, ocultar=False, verificar=False):
    if ocultar:
        topo, redes = redactar(topo), redactar(redes)
    root, cajas, textos, bandas = generar(topo, redes)
    errores = comprobar(cajas, textos)
    if verificar and errores:
        raise ValueError('\n'.join(errores))
    salida = Path(salida)
    salida.mkdir(parents=True, exist_ok=True)
    svg = salida / 'diagrama.svg'
    ET.ElementTree(root).write(svg, encoding='utf-8', xml_declaration=True)
    conversor = shutil.which('rsvg-convert')
    if conversor:
        subprocess.run([conversor, str(svg), '-o', str(salida/'diagrama.png')], check=True)
        recortes = salida/'recortes'
        recortes.mkdir(exist_ok=True)
        # Recortes por nodo: ampliación 2x sin depender de utilidades de imagen.
        for i, (_, x, y, w, h) in enumerate(cajas):
            root.set('viewBox', f'{x-8} {y-8} {w+16} {h+16}')
            root.set('width', str((w+16)*2))
            root.set('height', str((h+16)*2))
            subprocess.run([conversor, '-o', str(recortes/f'{i:03}.png')],
                           input=ET.tostring(root), check=True)
    return len(topo.get('nodos', [])), errores, bool(conversor)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--topologia', required=True, type=Path)
    parser.add_argument('--redes', type=Path)
    parser.add_argument('--salida', required=True, type=Path)
    parser.add_argument('--redactar', action='store_true')
    parser.add_argument('--comprobar', action='store_true')
    args = parser.parse_args()
    try:
        nodos, errores, png = exportar(json.loads(args.topologia.read_text()),
            json.loads(args.redes.read_text()) if args.redes else None,
            args.salida, args.redactar, args.comprobar)
        print(f'{nodos} nodos; {len(errores)} errores de cajas/texto; SVG' + (' + PNG y recortes' if png else '; PNG no disponible (falta rsvg-convert)'))
        return 0
    except (ValueError, OSError, KeyError, subprocess.CalledProcessError) as error:
        print(f'Error de exportación: {type(error).__name__}', file=sys.stderr)
        if isinstance(error, ValueError) and str(error).startswith(('Solape:', 'Texto fuera')):
            print(str(error), file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main())
