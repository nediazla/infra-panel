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


class Cajas(list):
    """Cajas con parentesco explícito: la mera contención no autoriza solapes."""
    def __init__(self):
        super().__init__()
        self.padres = {}


def comprobar(cajas, textos):
    errores = []
    padres = getattr(cajas, 'padres', {})
    por_id = {c[0]: c for c in cajas}
    def ancestro(a, b):
        while b in padres:
            b = padres[b]
            if a == b:
                return True
        return False
    for nombre, padre in padres.items():
        _, x, y, w, h = por_id[nombre]
        _, a, b, c, d = por_id[padre]
        if x < a or y < b or x+w > a+c or y+h > b+d:
            errores.append(f'Caja fuera de contenedor: {nombre}')
    for i, (nombre, x, y, w, h) in enumerate(cajas):
        for otro, a, b, c, d in cajas[i+1:]:
            if x < a+c and a < x+w and y < b+d and b < y+h:
                if not ancestro(nombre, otro) and not ancestro(otro, nombre):
                    errores.append(f'Solape: {nombre} / {otro}')
    for nombre, x, y, ancho, alto, caja in textos:
        _, a, b, w, h = caja
        if x < a or y-alto < b or x+ancho > a+w or y > b+h:
            errores.append(f'Texto fuera de caja: {nombre}')
    return errores


IP_RE = re.compile(r'(?<![\w:])(?:\d{1,3}\.){3}\d{1,3}(?:/\d+)?(?!\w)|(?<![\w:])(?:[0-9a-fA-F]{0,4}:){2,}[0-9a-fA-F:]*(?:/\d+)?')


FRAG_PAREN = re.compile(r'\s*\(\s*\.\d{1,3}(?:\s*[-,]\s*\.?\d{1,3})*(?:\s*,[^)]*)?\)')   # (.235)  (.100-.199)  (.2, WAN)
FRAG_BARE = re.compile(r'(?<=\s)\.\d{1,3}\b')                                                    # " .156" al final de un nombre


def sin_fragmentos(texto):
    """Quita los últimos octetos sueltos de una IP (no toca versiones como 16.12.14 ni 9.2)."""
    texto = FRAG_BARE.sub('', FRAG_PAREN.sub('', texto))
    return re.sub(r'\s+([,;.)])', r'\1', re.sub(r'\s{2,}', ' ', texto)).strip()


def sin_direcciones(valor):
    if isinstance(valor, dict):
        return {k: sin_direcciones(v) for k, v in valor.items() if k.lower() != 'snmp'}
    if isinstance(valor, list):
        return [sin_direcciones(v) for v in valor]
    return sin_fragmentos(IP_RE.sub('[IP oculta]', valor)) if isinstance(valor, str) else valor


def generar(topo, redes=None, sin_ips=False, vista='completa'):
    # Lista blanca: no se consulta el valor de campos de conexión o credenciales.
    campos = ('id', 'nombre', 'tipo', 'ip', 'so', 'padre', 'grupo', 'red', 'punteado', 'enlace')
    nodos = [{k: n[k] for k in campos if k in n} for n in topo.get('nodos', [])]
    enlaces = [{k: e[k] for k in ('a', 'b', 'velocidad_mbps', 'punteado', 'tipo') if k in e}
               for e in topo.get('enlaces', [])]
    if sin_ips:
        nodos, redes = sin_direcciones(nodos), sin_direcciones(redes)
    por_id = {n['id']: n for n in nodos}
    if len(por_id) != len(nodos):
        raise ValueError('IDs duplicados')
    def cadena(id_, camino=()):
        if id_ in camino:
            raise ValueError('Ciclo de padres')
        padre = por_id[id_].get('padre')
        if padre and padre not in por_id:
            raise ValueError('Padre inexistente')
        return [id_] + (cadena(padre, camino+(id_,)) if padre else [])
    for id_ in por_id:
        cadena(id_)
    for e in enlaces:
        if e['a'] not in por_id or e['b'] not in por_id:
            raise ValueError('Enlace con extremo inexistente')
    ancho = 2200
    root = ET.Element(f'{{{NS}}}svg', width=str(ancho))
    def elemento(tag, **attrs):
        return ET.SubElement(root, f'{{{NS}}}{tag}', {k.replace('_', '-'): str(v) for k, v in attrs.items()})
    cajas, textos, posiciones = Cajas(), [], {}
    colores = ('#dbeafe', '#dcfce7', '#fef3c7', '#ede9fe', '#ffe4e6')
    grupos = sorted({n.get('grupo') or 'Infraestructura' for n in nodos})
    palette = {g: colores[i % len(colores)] for i, g in enumerate(grupos)}
    def caja(id_, x, y, w, h, padre=None, color='white'):
        c = (id_, x, y, w, h)
        cajas.append(c)
        posiciones[id_] = c
        if padre:
            cajas.padres[id_] = padre
        elemento('rect', x=x, y=y, width=w, height=h, rx=10, fill=color, stroke='#94a3b8')
        return c
    def texto(contenido, x, y, c, size=16):
        el = elemento('text', x=x, y=y, font_family='monospace', font_size=size, fill='#172033')
        el.text = str(contenido)
        textos.append((str(contenido), x, y, len(str(contenido))*size*.65, size+2, c))
    def lineas(contenido, c, y, size=16):
        ls = textwrap.wrap(str(contenido), max(1, int((c[3]-28)/(size*.65)))) or ['—']
        for l in ls:
            texto(l, c[1]+14, y, c, size)
            y += size+6
        return y
    def tarjeta(n, x, y, w, padre=None):
        vals = [n.get('nombre') or n['id'], n.get('tipo') or 'equipo']
        if n.get('ip'):
            vals.append(n['ip'])
        size = 16
        h = 20 + sum(max(1,len(textwrap.wrap(str(v), int((w-28)/(size*.65))))) for v in vals)*22
        c = caja(n['id'], x,y,w,h,padre, palette[n.get('grupo') or 'Infraestructura'])
        yy=y+26
        for v in vals:
            yy=lineas(v,c,yy)
        return h
    elemento('rect', width='100%', height='100%', fill='#f5f7fb')
    lienzo = ('lienzo',0,0,ancho,10**7)
    texto('TOPOLOGÍA · '+vista.upper(),40,32,lienzo,22)
    red = [n for n in nodos if n.get('tipo') in ('internet','router','switch','wifi','extensor')]
    red.sort(key=lambda n: (len(cadena(n['id'])), nodos.index(n)))
    hosts=[h for h in nodos if h.get('tipo')=='hipervisor']
    ids_red={n['id'] for n in red}
    ids_host={h['id'] for h in hosts}
    # Enlaces implícitos (padre → hijo) además de los declarados.
    pares={frozenset((e['a'],e['b'])) for e in enlaces}
    for n in nodos:
        if n.get('padre') and frozenset((n['id'],n['padre'])) not in pares:
            enlaces.append({'a':n['padre'],'b':n['id'],'punteado':n.get('punteado'), 'tipo':n.get('tipo','')})
    filas=[red[i:i+7] for i in range(0,len(red),7)]
    pos_fila={n['id']:(fi,ci) for fi,f in enumerate(filas) for ci,n in enumerate(f)}
    # Arcos entre equipos no contiguos de una misma fila: el nivel más bajo libre, para que los cortos queden dentro de los largos.
    niveles,usos={},{}
    for fi in range(len(filas)):
        saltos=sorted({tuple(sorted((pos_fila[e['a']][1],pos_fila[e['b']][1]))) for e in enlaces
                       if e['a'] in pos_fila and e['b'] in pos_fila and pos_fila[e['a']][0]==pos_fila[e['b']][0]==fi
                       and abs(pos_fila[e['a']][1]-pos_fila[e['b']][1])>1}, key=lambda t:(t[1]-t[0],t[0]))
        ocupados={}
        for i,j in saltos:
            nv=0
            while any(not (j<a or b<i) for a,b in ocupados.get(nv,[])): nv+=1
            ocupados.setdefault(nv,[]).append((i,j)); niveles[(fi,i,j)]=nv
        for e in enlaces:
            a,b=e['a'],e['b']
            if a in pos_fila and b in pos_fila and pos_fila[a][0]==pos_fila[b][0]==fi and abs(pos_fila[a][1]-pos_fila[b][1])>1:
                usos[a]=usos.get(a,0)+1; usos[b]=usos.get(b,0)+1
    y=70
    fila_top,fila_fondo=[],[]
    for fi,fila in enumerate(filas):
        nivs=[v+1 for (f,_,_),v in niveles.items() if f==fi]
        yy=y+28+26*max(nivs,default=0)
        alturas=[tarjeta(n,40+i*305,yy,275) for i,n in enumerate(fila)]
        fila_top.append(yy); fila_fondo.append(yy+max(alturas,default=0))
        y=yy+max(alturas,default=0)+40
    red_fin=y
    invitados={h['id']:[n for n in nodos if n['id']!=h['id'] and h['id'] in cadena(n['id'])[1:]] for h in hosts}
    y+=100
    for inicio in range(0,len(hosts),1):
        fin=y
        for col,h in enumerate(hosts[inicio:inicio+1]):
            x=40
            hc=caja(h['id'],x,y,2120,100)
            yy=y+28
            for v in (h.get('nombre') or h['id'], ' · '.join(str(h[k]) for k in ('ip','so') if h.get(k)) or 'Hipervisor'):
                yy=lineas(v,hc,yy)
            yy+=16
            hijos=invitados[h['id']]
            if vista=='compacta':
                lxc=sum(n.get('tipo')=='lxc' for n in hijos)
                vm=sum(n.get('tipo')=='vm' for n in hijos)
                yy=lineas(f'{lxc} contenedores · {vm} VM',hc,yy)+12
            elif not hijos:
                yy=lineas('sin máquinas registradas en la topología',hc,yy)+4
            else:
                # Una sección por puente virtual y grupo; invitados directos también agrupados.
                secciones={}
                for n in hijos:
                    if n.get('tipo')=='vswitch':
                        continue
                    puente=next((a for a in cadena(n['id'])[1:] if por_id[a].get('tipo')=='vswitch'), None)
                    secciones.setdefault((puente,n.get('grupo') or 'Infraestructura'),[]).append(n)
                for n in hijos:
                    if n.get('tipo') == 'vswitch' and not any(k[0] == n['id'] for k in secciones):
                        secciones[(n['id'], n.get('grupo') or 'Infraestructura')] = []
                for (puente,grupo),miembros in secciones.items():
                    sid='seccion-'+h['id']+'-'+str(len(cajas))
                    sc=caja(sid,x+16,yy,2088,40,h['id'],palette[grupo])
                    titulo=grupo
                    if puente:
                        p=por_id[puente]
                        titulo+=' · '+str(p.get('nombre') or puente)+' · '+str(p.get('red') or 'sin red declarada')
                    sy=lineas(titulo,sc,yy+26)+8
                    for j in range(0,len(miembros),5):
                        hs=[tarjeta(n,x+28+i*416,sy,404,sid) for i,n in enumerate(miembros[j:j+5])]
                        sy+=max(hs)+12
                    nuevo=(sc[0],sc[1],sc[2],sc[3],sy-yy)
                    cajas[cajas.index(sc)]=nuevo
                    posiciones[sid]=nuevo
                    # Actualiza rectángulo de fondo, localizado por posición de inserción.
                    for el in root:
                        if el.tag.endswith('rect') and el.get('x')==str(sc[1]) and el.get('y')==str(sc[2]):
                            el.set('height',str(nuevo[4]))
                    yy=sy+14
            nuevo=(hc[0],x,y,2120,yy-y+8)
            cajas[cajas.index(hc)]=nuevo
            posiciones[h['id']]=nuevo
            for el in root:
                if el.tag.endswith('rect') and el.get('x')==str(x) and el.get('y')==str(y):
                    el.set('height',str(nuevo[4]))
            fin=max(fin,yy+8)
        y=fin+65
    otros=[n for n in nodos if n not in red and n not in hosts and not any(n in v for v in invitados.values())]
    if otros:
        texto('EQUIPOS · PC / IoT / móviles / externos',40,y+22,lienzo)
        y+=40
        for j in range(0,len(otros),6):
            hs=[tarjeta(n,40+i*355,y,330) for i,n in enumerate(otros[j:j+6])]
            y+=max(hs)+14
    # Cables: vecinos de la cadena → segmento recto; saltos → arcos anidados sobre la fila; servidores → un tronco común por la izquierda.
    contador=0
    def trazo(e,d,lx,ly,texto_etiqueta=None,ancho_et=50):
        nonlocal contador
        g,color,label=velocidad(e)
        label=texto_etiqueta or label
        dash=e.get('punteado') or re.search(r'wifi|wi-fi|inal[aá]mbr|extensor',str(e.get('tipo','')),re.I)
        elemento('path',d=d,stroke=color,stroke_width=g,fill='none',stroke_dasharray='5 5' if dash else 'none')
        etiqueta=(f'enlace-{contador}', lx-2, ly-16, ancho_et, 20)
        cajas.append(etiqueta)
        texto(label,lx,ly,etiqueta,12)
        contador+=1
    vistos={}
    buses={}
    for e in enlaces:
        a,b=e['a'],e['b']
        if a in pos_fila and b in pos_fila:
            (fa,ia),(fb,ib)=pos_fila[a],pos_fila[b]
            if fa==fb and abs(ia-ib)==1:
                izq,der=(a,b) if ia<ib else (b,a)
                li,ld=posiciones[izq],posiciones[der]
                hueco=ld[1]-(li[1]+li[3]); texto_e=velocidad(e)[2]; ancho_e=len(texto_e)*8+6
                cy=fila_top[fa]+30
                if ancho_e<=hueco-2:   # cabe en el hueco entre las dos tarjetas: la etiqueta va pegada a su línea
                    trazo(e,f'M {li[1]+li[3]} {cy} H {ld[1]}',li[1]+li[3]+(hueco-ancho_e)/2+2,cy-5,None,ancho_e)
                else:
                    trazo(e,f'M {li[1]+li[3]} {cy} H {ld[1]}',(li[1]+li[3]+ld[1])/2-10,fila_top[fa]-6)
            elif fa==fb:
                i,j=sorted((ia,ib))
                lane=fila_top[fa]-30-26*niveles[(fa,i,j)]
                xs=[]
                for n in (a,b):
                    pn=posiciones[n]; k=vistos.get(n,0); vistos[n]=k+1
                    xs.append(pn[1]+pn[3]/2+(k-(usos[n]-1)/2)*12)
                top=fila_top[fa]
                trazo(e,f'M {xs[0]} {top} V {lane} H {xs[1]} V {top}',(xs[0]+xs[1])/2-10,lane-4)
            else:   # filas distintas: de la de arriba a la de abajo por el hueco que las separa
                alto,bajo=sorted((fa,fb))
                a,b=(a,b) if fa<fb else (b,a)
                pa,pb=posiciones[a],posiciones[b]
                midy=(fila_fondo[alto]+fila_top[bajo])/2
                ax,bx=pa[1]+pa[3]/2,pb[1]+pb[3]/2
                trazo(e,f'M {ax} {pa[2]+pa[4]} V {midy} H {bx} V {pb[2]}',(ax+bx)/2-10,midy-4)
        elif (a in pos_fila and b in ids_host) or (b in pos_fila and a in ids_host):
            red_id,host=(a,b) if a in pos_fila else (b,a)
            buses.setdefault(red_id,[]).append((e,host))
    # Troncos hacia los servidores: sale del equipo de red, recorre el margen izquierdo y entra por el lado de cada tarjeta.
    for gi,(red_id,lista) in enumerate(buses.items()):
        pa=posiciones[red_id]; ax=pa[1]+pa[3]/2; fondo=pa[2]+pa[4]
        busy=fila_fondo[pos_fila[red_id][0]]+14+10*gi
        porhost={}
        for e,host in lista:
            porhost.setdefault(host,[]).append(e)
        for host,es in porhost.items():
            ph=posiciones[host]; yh=ph[2]+26
            cuenta={}
            for x in es:
                l=velocidad(x)[2]; cuenta[l]=cuenta.get(l,0)+1
            etiqueta='+'.join(f'{n}×{l}' if n>1 else l for l,n in cuenta.items())   # varios cables al mismo servidor: «2×1G»
            trazo(max(es,key=lambda x:velocidad(x)[0]),f'M {ax} {fondo} V {busy} H 20 V {yh} H {ph[1]}',26,ph[2]-10,etiqueta)
    y+=20
    texto('ENLACES · gris fino: 1G sin dato · discontinuo: inalámbrico',40,y+20,lienzo)
    for i,v in enumerate((100,1000,2500,10000)):
        g,color,label=velocidad({'velocidad_mbps':v})
        xx=40+i*200
        elemento('line',x1=xx,y1=y+45,x2=xx+60,y2=y+45,stroke=color,stroke_width=g)
        texto(label,xx+70,y+50,lienzo)
    y+=80
    if redes is not None:
        texto('REDES · nombre / CIDR / VLAN / puerta / DHCP / uso / acceso',40,y+20,lienzo)
        y+=40
        for j in range(0,len(redes),3):
            alturas=[]
            for i,r in enumerate(redes[j:j+3]):
                vals=[str(r.get('nombre') or 'Red'), ' · '.join(str(r.get(k) if r.get(k) is not None else '—') for k in ('cidr','vlan','puerta'))]
                vals += [str(r.get(k) or '—') for k in ('dhcp','uso','acceso')]
                w=690
                h=24+sum(len(textwrap.wrap(v,int((w-28)/(15*.65)))) or 1 for v in vals)*21
                c=caja('red-'+str(j+i),40+i*715,y,w,h)
                yy=y+26
                for v in vals:
                    yy=lineas(v,c,yy,15)
                alturas.append(h)
            y+=max(alturas,default=0)+14
    root[0].set('width', str(ancho))
    root[0].set('height', str(y+30))
    root.set('height',str(y+30))
    root.set('viewBox',f'0 0 {ancho} {y+30}')
    textos=[(n,x,a,w,h,('lienzo',0,0,ancho,y+30) if c[0]=='lienzo' else posiciones.get(c[0],c)) for n,x,a,w,h,c in textos]
    return root,cajas,textos,[]


def exportar(topo, redes, salida, ocultar=False, verificar=False, sin_ips=False, vista='completa'):
    campos = ('id', 'nombre', 'tipo', 'ip', 'so', 'padre', 'grupo', 'red', 'punteado', 'enlace')
    topo = {'nodos': [{k: n[k] for k in campos if k in n} for n in topo.get('nodos', [])],
            'enlaces': [{k: e[k] for k in ('a','b','velocidad_mbps','punteado','tipo') if k in e} for e in topo.get('enlaces', [])]}
    if ocultar:
        topo, redes = redactar(topo), redactar(redes)
    root, cajas, textos, bandas = generar(topo, redes, sin_ips, vista)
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
    parser.add_argument('--sin-ips', action='store_true')
    parser.add_argument('--vista', choices=('completa', 'compacta'), default='completa')
    args = parser.parse_args()
    try:
        nodos, errores, png = exportar(json.loads(args.topologia.read_text()),
            json.loads(args.redes.read_text()) if args.redes else None,
            args.salida, args.redactar, args.comprobar, args.sin_ips, args.vista)
        print(f'{nodos} nodos; {len(errores)} errores de cajas/texto; SVG' + (' + PNG y recortes' if png else '; PNG no disponible (falta rsvg-convert)'))
        return 0
    except (ValueError, OSError, KeyError, subprocess.CalledProcessError) as error:
        print(f'Error de exportación: {type(error).__name__}', file=sys.stderr)
        if isinstance(error, ValueError) and str(error).startswith(('Solape:', 'Texto fuera')):
            print(str(error), file=sys.stderr)
        return 1


if __name__ == '__main__':
    sys.exit(main())
