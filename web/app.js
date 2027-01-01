'use strict';
(() => {
  const $ = id => document.getElementById(id);
  let token = '';
  let activePage = 'ambient';
  let busy = false;
  const metricsPages = new Set(['ambient', 'vitals']);
  const show = (id, value) => { $(id).textContent = value; };
  const fraction = n => Math.max(0, Math.min(100, n || 0));
  const bar = (id, n) => { $(id).style.width = fraction(n) + '%'; };
  const percent = n => n == null || n < 0 ? 'N/A' : `${Math.round(n)}%`;
  const mib = n => n == null || n < 0 ? 'N/A' : `${Math.round(n)} MiB`;
  const rate = n => {
    if (!Number.isFinite(n) || n < 0) return '--';
    const units = ['B/s', 'KiB/s', 'MiB/s', 'GiB/s'];
    let i = 0;
    while (n >= 1024 && i < units.length - 1) { n /= 1024; i++; }
    return `${n < 10 ? n.toFixed(1) : Math.round(n)} ${units[i]}`;
  };
  const uptime = s => {
    if (s < 0) return '--';
    const minutes = Math.floor(s / 60);
    return `${Math.floor(minutes / 1440)}d ${Math.floor(minutes % 1440 / 60)}h ${minutes % 60}m`;
  };
  const setStatus = (message, cls = '') => {
    show('status', message);
    $('status-dot').className = `status-dot ${cls}`;
  };
  function clock() {
    const now = new Date();
    show('clock', now.toLocaleTimeString(undefined, { hour:'2-digit', minute:'2-digit', hour12:false }));
    show('date', now.toLocaleDateString(undefined, { weekday:'long', day:'2-digit', month:'long', year:'numeric' }));
  }
  function render(d) {
    const used = d.ram_used_mib, total = d.ram_total_mib;
    const ramText = total > 0 ? `${(used / 1024).toFixed(1)} GiB` : 'N/A';
    const sleeping = d.nvidia_sleeping === 1 ? 'Sleeping' : d.nvidia_sleeping === 0 ? 'Awake' : 'Unavailable';
    show('uptime', uptime(d.uptime_sec));
    show('battery', percent(d.battery) + (d.ac === 1 ? ' ⚡' : ''));
    show('cpu', percent(d.cpu)); bar('cpu-bar', d.cpu);
    show('ram', ramText); bar('ram-bar', total > 0 ? used / total * 100 : 0);
    show('gpu', percent(d.amd_gpu)); bar('gpu-bar', d.amd_gpu);
    show('nvidia', sleeping);
    show('down', rate(d.net_down_bps)); show('up', rate(d.net_up_bps));
    show('v-cpu', percent(d.cpu));
    show('v-temp', d.cpu_temp_available ? `${d.cpu_temp.toFixed(1)}°C` : 'Temperature unavailable');
    show('v-ram', ramText);
    show('v-ram-total', total > 0 ? `${(total / 1024).toFixed(1)} GiB total` : 'Memory unavailable');
    show('v-swap', mib(d.swap_used_mib));
    show('v-gpu', percent(d.amd_gpu)); show('v-nvidia', `NVIDIA · ${sleeping}`);
    show('v-battery', percent(d.battery));
    show('v-ac', d.ac === 1 ? 'AC connected' : d.ac === 0 ? 'Battery power' : 'AC status unavailable');
    show('v-storage', d.storage_total_gib >= 0 ? `${d.storage_used_gib.toFixed(0)} / ${d.storage_total_gib.toFixed(0)}` : 'N/A');
    show('v-network', `${rate(d.net_down_bps)} / ${rate(d.net_up_bps)}`);
    show('v-disk', rate(d.disk_bps));
  }
  async function poll() {
    if (!token || busy || document.hidden || !metricsPages.has(activePage)) return;
    busy = true;
    try {
      const ctrl = new AbortController();
      const t = setTimeout(() => ctrl.abort(), 1700);
      let result;
      try {
        result = await fetch('/api/metrics', {
          headers: { 'X-POP-Token': token }, cache: 'no-store', signal: ctrl.signal
        });
      } finally { clearTimeout(t); }
      if (result.status === 401) {
        sessionStorage.removeItem('pop-token');
        token = '';
        $('auth').hidden = false;
        show('auth-error', 'The session token expired. Open the new POP URL.');
        setStatus('Pair again', 'down');
        return;
      }
      if (!result.ok) throw new Error(`HTTP ${result.status}`);
      render(await result.json());
      setStatus('LAN connected', 'up');
    } catch (e) {
      setStatus('Reconnecting', 'down');
    } finally { busy = false; }
  }
  function nav(page) {
    if (!$(`page-${page}`)) return;
    activePage = page;
    for (const el of document.querySelectorAll('.page')) {
      el.classList.toggle('selected', el.id === `page-${page}`);
      el.hidden = el.id !== `page-${page}`;
    }
    for (const b of document.querySelectorAll('.tab')) {
      const selected = b.dataset.page === page;
      b.classList.toggle('selected', selected);
      b.setAttribute('aria-pressed', String(selected));
    }
    if (metricsPages.has(page)) poll();
  }
  function connect(value) {
    if (!/^[0-9a-fA-F]{64}$/.test(value)) {
      show('auth-error', 'Enter a valid 64-character hexadecimal token.');
      return;
    }
    token = value;
    sessionStorage.setItem('pop-token', token);
    $('auth').hidden = true;
    setStatus('Connecting');
    poll();
  }
  const marks = $('tick-marks');
  for (let i = 0; i < 60; i++) {
    const theta = i * Math.PI / 30;
    const start = i % 5 === 0 ? 88 : 92;
    const el = document.createElementNS('http://www.w3.org/2000/svg', 'line');
    el.setAttribute('x1', 110 + Math.sin(theta) * start);
    el.setAttribute('y1', 110 - Math.cos(theta) * start);
    el.setAttribute('x2', 110 + Math.sin(theta) * 99);
    el.setAttribute('y2', 110 - Math.cos(theta) * 99);
    el.setAttribute('stroke', i % 5 === 0 ? '#c4b2ff' : '#536077');
    el.setAttribute('stroke-width', i % 5 === 0 ? '1.3' : '.65');
    marks.appendChild(el);
  }
  document.querySelectorAll('.tab').forEach(el => el.addEventListener('click', () => nav(el.dataset.page)));
  $('connect').addEventListener('click', () => connect($('token-input').value.trim()));
  $('token-input').addEventListener('keydown', e => { if (e.key === 'Enter') connect(e.target.value.trim()); });
  $('fullscreen').addEventListener('click', async () => {
    if (!document.fullscreenElement) {
      try { await document.documentElement.requestFullscreen(); } catch {}
      try { await screen.orientation.lock('landscape'); } catch {}
    } else {
      try { await document.exitFullscreen(); } catch {}
    }
  });
  const fragment = location.hash.slice(1);
  const saved = sessionStorage.getItem('pop-token') || '';
  if (/^[0-9a-fA-F]{64}$/.test(fragment)) {
    connect(fragment);
    // Never put pairing credentials into network request paths or browser history.
    history.replaceState(null, '', location.pathname);
  } else if (/^[0-9a-fA-F]{64}$/.test(saved)) connect(saved);
  else $('auth').hidden = false;
  clock(); setInterval(clock, 1000);
  setInterval(poll, 2500);
  document.addEventListener('visibilitychange', () => { if (!document.hidden) poll(); });
})();
