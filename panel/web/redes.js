// Tabla independiente del registro de dispositivos: disponible aunque falle UniFi.
window.pintarRedes = function (redes = []) {
  const escapar = (valor) => String(valor ?? '—').replace(/[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
  const campos = ['nombre', 'cidr', 'vlan', 'puerta', 'dhcp', 'uso', 'acceso'];
  document.querySelector('#redes').innerHTML = `<h3>Redes</h3><div class="table-scroll"><table>
    <thead><tr>${['Red', 'CIDR', 'VLAN', 'Puerta', 'DHCP', 'Uso', 'Acceso desde casa'].map(t => `<th>${t}</th>`).join('')}</tr></thead>
    <tbody>${(redes || []).map(r => `<tr>${campos.map(c => `<td>${escapar(r[c])}</td>`).join('')}</tr>`).join('') || '<tr><td colspan="7" class="ayuda">No hay redes configuradas</td></tr>'}</tbody>
  </table></div>`;
};
