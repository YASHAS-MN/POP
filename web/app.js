'use strict';
(() => {
  const $ = id => document.getElementById(id);
  let paired = false;
  let socket = null;
  let retry = null;
  let pending = null;
  let delay = 1000;
  let activePage = 'ambient';
  let busy = false;
  let desktopBusy = false;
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
  const active = () => !document.hidden;
  const wantSocket = () => paired && active() && metricsPages.has(activePage);
  async function api(path, options = {}) {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), 4500);
    try {
      return await fetch(path, { cache: 'no-store', credentials: 'same-origin', ...options, signal: ctrl.signal });
    } finally { clearTimeout(timer); }
  }
  function stopSocket() {
    clearTimeout(retry); retry = null;
    clearTimeout(pending); pending = null;
    if (socket) { const old = socket; socket = null; old.close(); }
  }
  function unpaired(message = 'Open a fresh pairing link from the PC.') {
    paired = false; stopSocket(); stopSpectrum(); activityUnavailable('Pairing required.'); desktopUnavailable('Pairing required.');
    $('auth').hidden = false;
    show('auth-error', message);
    setStatus('Pair again', 'down');
  }
  async function checkSession() {
    try {
      const r = await api('/api/session');
      if (r.status === 401) { unpaired(); return false; }
      if (!r.ok) throw new Error('session unavailable');
      paired = true; $('auth').hidden = true; return true;
    } catch {
      setStatus('Reconnecting', 'down'); return false;
    }
  }
  function schedule() {
    if (!active() || !metricsPages.has(activePage) || retry) return;
    retry = setTimeout(async () => {
      retry = null;
      if (!active() || !metricsPages.has(activePage)) return;
      if (await checkSession()) startSocket();
      else if ($('auth').hidden) schedule();
    }, delay);
    delay = Math.min(delay * 2, 15000);
  }
  function poll() {
    if (!wantSocket() || !socket || socket.readyState !== WebSocket.OPEN || pending) return;
    try {
      socket.send('metrics');
      const current = socket;
      pending = setTimeout(() => { pending = null; if (socket === current) current.close(); }, 4500);
    } catch { if (socket) socket.close(); }
  }
  function startSocket() {
    if (!wantSocket() || socket) return;
    const ws = new WebSocket('wss://' + location.host + '/api/ws');
    socket = ws;
    ws.onopen = () => { if (socket === ws) { setStatus('Secure LAN', 'up'); poll(); } };
    ws.onmessage = e => {
      if (socket !== ws) return;
      clearTimeout(pending); pending = null;
      try { render(JSON.parse(e.data)); delay = 1000; setStatus('Secure LAN', 'up'); }
      catch { ws.close(); }
    };
    ws.onclose = () => {
      if (socket !== ws) return;
      socket = null; clearTimeout(pending); pending = null;
      setStatus('Reconnecting', 'down'); schedule();
    };
    ws.onerror = () => { if (socket === ws) ws.close(); };
  }
  const workspaceGrid = document.querySelector('.workspace-grid');
  const workspaceHint = workspaceGrid.parentElement.querySelector('.hint');
  const workspaceButtons = [...workspaceGrid.querySelectorAll('button')];
  const actionButtons = [...document.querySelectorAll('[data-action]')];
  const powerButtons = [...document.querySelectorAll('[data-power]')];
  const windowGrid = $('open-windows');
  let windowSignature = '';
  let commandBusy = false;
  function desktopUnavailable(message) {
    actionButtons.concat(powerButtons).forEach(b => b.disabled = true);
    $('phone-atlas').disabled = true;
    windowGrid.replaceChildren(); windowSignature = '';
    $('atlas-list').hidden = true; $('atlas-list').replaceChildren();
    workspaceButtons.forEach(b => { b.disabled = true; b.removeAttribute('aria-current'); b.style.borderColor = ''; });
    workspaceHint.textContent = message;
  }
  async function desktop() {
    if (!paired || !active() || activePage !== 'desktop' || desktopBusy) return;
    desktopBusy = true;
    try {
      const r = await api('/api/desktop');
      if (r.status === 401) return unpaired();
      if (!r.ok) { if (r.status !== 429) desktopUnavailable('Hyprland session unavailable.'); return; }
      const d = await r.json();
      workspaceButtons.forEach((b,i) => {
        const current = d.active === i+1;
        const occupied = d.workspaces.find(w => w.id === i+1);
        b.disabled = !d.can_switch;
        b.setAttribute('aria-current', current ? 'true' : 'false');
        b.style.borderColor = current ? '#c4b2ff' : '';
        b.title = occupied ? occupied.windows + ' open windows' : 'No windows';
      });
      actionButtons.forEach(b => b.disabled = !d.can_control);
      powerButtons.forEach(b => b.disabled = !d.can_power);
      $('phone-atlas').disabled = !d.can_control;
      $('control-hint').textContent = d.can_control ? (d.can_power ? 'Desktop and confirmed power controls enabled.' : 'Desktop controls enabled. Power disabled.') : 'Enable controls locally on the PC.';
      const windows = Array.isArray(d.windows) ? d.windows : [];
      const signature = JSON.stringify([d.can_control,windows]);
      if (signature !== windowSignature) {
        windowSignature = signature; windowGrid.replaceChildren();
        windows.forEach(w => {
          const button = document.createElement('button');
          button.textContent = (w.focused ? '● ' : '') + w.class + (w.workspace == null ? '' : ' · ' + w.workspace);
          button.disabled = !d.can_control;
          button.addEventListener('click', () => command('/api/focus', {id:w.id}));
          windowGrid.appendChild(button);
        });
      }
      workspaceHint.textContent = 'Workspace ' + (d.active ?? '—') + ' · ' + d.client_count +
        ' open applications/windows · ' + (d.can_switch ? 'Switching enabled' : 'Read-only');
      setStatus('Secure LAN','up');
    } catch { desktopUnavailable('Connection unavailable.'); setStatus('Reconnecting','down'); }
    finally { desktopBusy = false; }
  }
  workspaceButtons.forEach((b,i) => b.addEventListener('click', async () => {
    if (b.disabled || !paired || !active()) return;
    try {
      const r = await api('/api/workspace',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:i+1})});
      if (r.status === 401) return unpaired();
      if (!r.ok) { workspaceHint.textContent = 'Workspace switch unavailable.'; return; }
      desktop();
    } catch { desktopUnavailable('Connection unavailable.'); }
  }));
  async function command(path, data) {
    if (commandBusy || !paired || !active() || activePage !== 'desktop') return;
    commandBusy = true;
    try {
      const r = await api(path,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});
      if (r.status === 401) return unpaired();
      $('control-hint').textContent = r.ok ? 'Action requested.' : 'Action unavailable or denied.';
      if (r.ok) desktop();
    } catch { desktopUnavailable('Connection unavailable.'); }
    finally { commandBusy = false; }
  }
  actionButtons.forEach(b => b.addEventListener('click', () => {if (!b.disabled) command('/api/action',{id:b.dataset.action});}));
  powerButtons.forEach(b => b.addEventListener('click', async () => {
    if (b.disabled || commandBusy || !paired || !active() || activePage !== 'desktop') return;
    commandBusy = true;
    const action = b.dataset.power;
    try {
      const opts = data => ({method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});
      const r = await api('/api/power/prepare',opts({action}));
      if (r.status === 401) return unpaired();
      if (!r.ok) throw new Error();
      const data = await r.json();
      if (!window.confirm(action.toUpperCase() + ' your laptop? Unsaved work or connection may be interrupted.')) return;
      if (!paired || !active() || activePage !== 'desktop') return;
      const q = await api('/api/power/confirm',opts({action,challenge:data.challenge}));
      if (q.status === 401) return unpaired();
      $('control-hint').textContent = q.ok ? 'Power action requested.' : 'Confirmation expired or action denied.';
    } catch { $('control-hint').textContent = 'Power request unavailable; check laptop before retrying.'; }
    finally { commandBusy = false; }
  }));
  $('phone-atlas').addEventListener('click', async () => {
    if ($('phone-atlas').disabled || !paired || !active()) return;
    const list = $('atlas-list');
    if (!list.hidden) {list.hidden = true; return;}
    try {
      const r = await api('/api/atlas');
      if (r.status === 401) return unpaired();
      if (!r.ok) throw new Error();
      const data = await r.json();
      if (!paired || !active() || activePage !== 'desktop') return;
      list.replaceChildren();
      for (const b of data.bindings) {
        const p = document.createElement('p');
        const mods = [[64,'Super'],[4,'Ctrl'],[8,'Alt'],[1,'Shift'],[2,'Caps'],[16,'Mod2'],[32,'Mod3'],[128,'Mod5']].filter(([mask]) => b.mods & mask).map(([,name]) => name);
        p.textContent = [...mods,b.key].join(' + ') + ' — ' + b.action;
        list.appendChild(p);
      }
      list.hidden = false;
    } catch { $('control-hint').textContent = 'Shortcut Atlas unavailable.'; }
  });
  // Activity has no server-side timer. Only the visible tab asks for data.
  let mediaBusy = false, statsBusy = false, mediaActionBusy = false;
  let spectrum = null, heartbeat = null;
  let activityGeneration = 0;
  let nextStats = 0, nextMedia = 0;
  const mediaButtons = [...document.querySelectorAll('[data-media]')];
  const bars = [...document.querySelectorAll('.sound-bars span')];
  const wantActivity = () => paired && active() && activePage === 'activity';
  const duration = s => {
    const m = Math.floor(s / 60);
    return m >= 60 ? Math.floor(m / 60) + 'h ' + m % 60 + 'm' : m + 'm';
  };
  function stopSpectrum(message = 'Off · starts only on request') {
    clearInterval(heartbeat); heartbeat = null;
    if (spectrum) { const old = spectrum; spectrum = null; old.close(); }
    bars.forEach(b => { b.style.height = '5px'; b.style.opacity = '.3'; });
    show('spectrum-toggle', 'Start spectrum'); show('spectrum-hint', message);
  }
  function activityUnavailable(message) {
    mediaButtons.forEach(b => b.disabled = true);
    $('spectrum-toggle').disabled = true; stopSpectrum();
    show('media-title', 'No active player'); show('media-detail', message);
    show('today-screen', '—'); show('today-streak', '—');
    show('screen-detail', 'Noctalia'); show('streak-detail', 'MAGELLAN cache');
    $('activity-apps').replaceChildren(); show('activity-hint', message);
  }
  async function media(force = false) {
    if (!wantActivity() || mediaBusy || (!force && Date.now() < nextMedia)) return;
    mediaBusy = true; nextMedia = Date.now()+5000;
    const generation = activityGeneration;
    try {
      const r = await api('/api/media');
      if (!wantActivity() || generation !== activityGeneration) return;
      if (r.status === 401) return unpaired();
      if (r.status === 429) return;
      if (!r.ok) { activityUnavailable('Activity disabled or unavailable.'); return; }
      const d = await r.json();
      if (!wantActivity() || generation !== activityGeneration) return;
      const n = d.now;
      show('media-title', n ? n.title || n.player : 'No active player');
      show('media-detail', n ? [n.artist,n.player,n.status].filter(Boolean).join(' · ') : 'Open a player that supports MPRIS. Install playerctl if missing.');
      mediaButtons.forEach(b => b.disabled = !d.can_control);
      $('spectrum-toggle').disabled = false;
      setStatus('Secure LAN','up');
    } catch { if (wantActivity()) { activityUnavailable('Connection unavailable.'); setStatus('Reconnecting','down'); } }
    finally { mediaBusy = false; }
  }
  async function productivity(force = false) {
    if (!wantActivity() || statsBusy || (!force && Date.now()<nextStats)) return;
    statsBusy = true; nextStats = Date.now()+30000;
    const generation = activityGeneration;
    try {
      const r = await api('/api/activity');
      if (!wantActivity() || generation !== activityGeneration) return;
      if (r.status === 401) return unpaired();
      if (r.status === 429) return;
      if (!r.ok) { show('activity-hint','Activity disabled or unavailable.'); return; }
      const d = await r.json();
      if (!wantActivity() || generation !== activityGeneration) return;
      show('today-screen', d.screen ? duration(d.screen.seconds) : '—');
      show('screen-detail', d.screen ? 'Tracked active time' : 'Noctalia data unavailable');
      show('today-streak', d.github && !d.github.stale ? (d.github.at_least ? '≥ ' : '') + d.github.days + 'd' : '—');
      show('streak-detail', d.github ? (d.github.stale ? 'Stale · ' : 'Cached · ') + d.github.as_of : 'MAGELLAN cache unavailable');
      const apps=$('activity-apps'); apps.replaceChildren();
      for (const app of d.screen?.apps || []) {
        const row=document.createElement('p'); row.textContent=app.name+' · '+duration(app.seconds); apps.appendChild(row);
      }
      show('activity-hint', d.date ? 'Desktop date · '+d.date : 'Desktop date unavailable');
    } catch { if (wantActivity()) show('activity-hint','Connection unavailable.'); }
    finally { statsBusy = false; }
  }
  mediaButtons.forEach(b => b.addEventListener('click', async () => {
    if (b.disabled || mediaActionBusy || !wantActivity()) return;
    mediaActionBusy=true;
    try {
      const r=await api('/api/media/action',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({id:b.dataset.media})});
      if (r.status===401) return unpaired();
      show('media-detail',r.ok?'Action requested.':'Player unavailable or action denied.');
      nextMedia=0;
    } catch {show('media-detail','Connection unavailable.');}
    finally {mediaActionBusy=false;}
  }));
  $('spectrum-toggle').addEventListener('click', () => {
    if (!wantActivity() || $('spectrum-toggle').disabled) return;
    if (spectrum) { stopSpectrum(); return; }
    const ws = new WebSocket('wss://'+location.host+'/api/spectrum');
    spectrum=ws; show('spectrum-toggle','Stop spectrum'); show('spectrum-hint','Connecting…');
    const ping=()=>{if(spectrum===ws && wantActivity() && ws.readyState===WebSocket.OPEN)ws.send('spectrum');};
    ws.onopen=()=>{if(spectrum!==ws)return;ping();heartbeat=setInterval(ping,2500);};
    ws.onmessage=e=>{
      if (spectrum!==ws || !wantActivity()) return;
      try {
        const d=JSON.parse(e.data);
        if (d.error) {stopSpectrum(d.error);return;}
        if (!Array.isArray(d.bars)||d.bars.length!==16) {stopSpectrum('Invalid spectrum frame');return;}
        bars.forEach((b,i)=>{const n=fraction(d.bars[i]);b.style.height=(5+n*.65)+'px';b.style.opacity=String(.3+n*.007);});
        show('spectrum-hint','Live · 10 FPS');
      } catch {stopSpectrum('Spectrum unavailable');}
    };
    ws.onclose=()=>{if(spectrum===ws)stopSpectrum('Spectrum stopped · tap to retry');};
    ws.onerror=()=>{if(spectrum===ws)stopSpectrum('Spectrum unavailable · tap to retry');};
  });
  async function refresh() {
    if (!active()) { stopSocket(); stopSpectrum(); activityGeneration++; return; }
    if (!paired && $('auth').hidden) { if (await checkSession()) return refresh(); if ($('auth').hidden) schedule(); return; }
    if (wantSocket()) startSocket();
    else { stopSocket(); if (paired && activePage === 'desktop') desktop(); if (wantActivity()) {media();productivity();} }
  }
  function nav(page) {
    if (!$(`page-${page}`)) return;
    if (activePage !== page) { activityGeneration++; stopSpectrum(); nextMedia=0; nextStats=0; }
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
    refresh();
  }
  async function connect(value) {
    if (busy) return;
    if (!/^[0-9a-fA-F]{64}$/.test(value)) {
      show('auth-error', 'Enter the 64-character one-time pairing ticket.'); return;
    }
    busy = true;
    try {
      const r = await api('/api/pair',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({ticket:value})});
      if (!r.ok) { unpaired('Pairing ticket expired or already used. Request a fresh QR on the PC.'); return; }
      paired = true; $('token-input').value = ''; $('auth').hidden = true;
      show('auth-error',''); setStatus('Connecting'); refresh();
    } catch { show('auth-error','Cannot reach POP over trusted HTTPS.'); }
    finally { busy = false; }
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
  async function boot() {
    try { sessionStorage.removeItem('pop-token'); } catch {} // v0.1 credentials no longer accepted
    const fragment = location.hash.slice(1);
    if (location.hash) history.replaceState(null, '', location.pathname);
    if (location.protocol !== 'https:') { unpaired('POP requires trusted HTTPS.'); return; }
    if (/^[0-9a-fA-F]{64}$/.test(fragment)) await connect(fragment);
    else if (await checkSession()) refresh();
    else if ($('auth').hidden) schedule();
  }
  clock(); setInterval(clock, 1000);
  setInterval(() => { if (active()) { poll(); desktop(); media(); productivity(); } },2500);
  document.addEventListener('visibilitychange', refresh);
  window.addEventListener('pagehide', () => {stopSocket(); stopSpectrum(); activityGeneration++;});
  window.addEventListener('pageshow', refresh);
  boot();
  let installPrompt = null;
  let swState = 'not registered';
  const installButton = $('install-app');
  if (matchMedia('(display-mode: standalone)').matches) installButton.hidden = true;
  window.addEventListener('beforeinstallprompt', e => {
    e.preventDefault(); installPrompt = e; installButton.textContent = 'Install app';
  });
  window.addEventListener('appinstalled', () => {installPrompt = null; installButton.hidden = true;});
  installButton.addEventListener('click', async () => {
    if (installPrompt) {
      const prompt = installPrompt; installPrompt = null;
      try {await prompt.prompt(); await prompt.userChoice;} catch {}
      return;
    }
    alert('Secure context: ' + window.isSecureContext + '\nService worker: ' + swState + '\nInstall prompt: not offered by browser\nUse browser menu > Add to Home screen / Install app if available. Otherwise bookmark POP and use fullscreen. Do not bypass TLS warnings.');
  });
  if (window.isSecureContext && "serviceWorker" in navigator) {
    navigator.serviceWorker.register("/sw.js").then(() => {swState = 'registered'; navigator.serviceWorker.ready.then(() => {swState = 'active';});}).catch(() => {swState = 'registration failed';});
  } else swState = 'unavailable';
})();
