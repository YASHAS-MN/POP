'use strict';
(() => {
  const $ = id => document.getElementById(id);
  const all = (q, root = document) => [...root.querySelectorAll(q)];
  const show = (id, v) => { const e = $(id); if (e.textContent !== v) e.textContent = v; };
  const json = data => ({method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(data)});
  const names = ['home','desktop','today','perf','music'];
  const nativeWrapper = /\bPOPAndroid\//.test(navigator.userAgent);
  let nativePaused = false;
  const visible = () => !document.hidden && !nativePaused;
  let page = 'home', paired = false, epoch = 0;
  const on = p => paired && visible() && page === p;

  // ---- Small building blocks -------------------------------------------------
  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  function cells(root, n) {
    for (let i = 0; i < n; i++) { const c = el('i'); c.style.setProperty('--i', (i / n).toFixed(3)); root.append(c); }
    return root;
  }
  // Lights the first part of a bar. Something above zero always shows one cell.
  function fill(root, part, tip = true) {
    const list = root.children, n = list.length;
    const k = part > 0 ? Math.max(1, Math.min(n, Math.round(part * n))) : 0;
    if (root.lit === k) return;
    root.lit = k;
    for (let i = 0; i < n; i++) { list[i].classList.toggle('on', i < k); list[i].classList.toggle('tip', tip && i === k - 1); }
  }
  function table(root, n, cols, rows) {
    for (let i = 0; i < cols; i++) {
      const u = el('u');
      for (let j = 0; j < rows; j++) { const c = el('i'); c.style.setProperty('--i', (n === 'x' ? i / cols : j / rows).toFixed(3)); u.append(c); }
      root.append(u);
    }
  }
  function appRows(root, list, cellCount) {
    while (root.children.length < list.length) {
      const r = el('div', 'row'); r.append(el('span'), cells(el('div', 'bar'), cellCount), el('b')); root.append(r);
    }
    while (root.children.length > list.length) root.lastChild.remove();
    const top = Math.max(...list.map(a => a.part), 0) || 1;
    list.forEach((a, i) => {
      const [name, bar, value] = root.children[i].children;
      name.textContent = a.name; value.textContent = a.text; fill(bar, a.part / top);
    });
  }
  function number(id, parts) { // [['9','h'],['26','m']]
    const root = $(id), key = JSON.stringify(parts);
    if (root.key === key) return;
    root.key = key; root.replaceChildren(...parts.flatMap(([n, u]) => u ? [n, el('s', '', u)] : [n]));
  }
  const percent = n => n == null || n < 0 ? '--' : Math.round(n) + '%';
  const time = s => { const m = Math.floor(s / 60); return m >= 60 ? Math.floor(m / 60) + 'h ' + m % 60 + 'm' : m + 'm'; };
  const clockTime = s => Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0');
  const rate = n => {
    if (!Number.isFinite(n) || n < 0) return '--';
    const u = ['B/s','KB/s','MB/s','GB/s']; let i = 0;
    while (n >= 1000 && i < 3) { n /= 1024; i++; }
    return (i && n < 10 ? n.toFixed(1) : Math.round(n)) + ' ' + u[i];
  };
  const size = m => m >= 1024 ? (m / 1024).toFixed(1) + ' GB' : Math.round(m) + ' MB';

  all('.meters .bar').forEach(b => cells(b, 44));
  cells($('song-bar'), 60);
  for (const id of ['cpu','ram']) table($('p-' + id + '-grid'), 'x', 20, 7);
  table($('sound'), 'y', 16, 8);
  table($('year'), 'y', 13, 7);
  all('.dt').forEach((d, i) => d.style.setProperty('--k', i));

  // ---- Connection --------------------------------------------------------------
  const online = ok => { $('offline').hidden = ok || !$('auth').hidden; };
  async function api(path, options = {}, limit = 4500) {
    const ctrl = new AbortController(), timer = setTimeout(() => ctrl.abort(), limit);
    try {
      const r = await fetch(path, {cache:'no-store',credentials:'same-origin',...options,signal:ctrl.signal});
      if (r.status === 401 && paired) unpaired();
      return r;
    } finally { clearTimeout(timer); }
  }
  // Reads for the page that is open. Anything that arrives after leaving it is dropped.
  const busy = new Set(), due = {};
  async function pull(path, every, where, use, limit) {
    const here = page;
    if (!where.includes(here) || !on(here) || busy.has(path) || Date.now() < (due[path] || 0)) return;
    busy.add(path); due[path] = Date.now() + every;
    try {
      const r = await api(path, {}, limit);
      if (r.status === 429) { due[path] = Date.now() + 1000; return; }
      const d = r.ok ? await r.json() : null;
      online(true);
      if (paired && where.includes(page)) use(d);
    } catch { due[path] = Date.now() + 4000; online(false); }
    finally { busy.delete(path); }
  }
  async function send(path, data) {
    if (!paired) return null;
    try { const r = await api(path, json(data)); online(true); return r; } catch { online(false); return null; }
  }
  function unpaired(message = 'Run the POP pairing command on your PC.') {
    paired = false; epoch++; stopSocket(); stopSound(); closePower();
    $('auth').hidden = false; $('offline').hidden = true; show('auth-error', message);
  }
  function welcome(d) {
    paired = true; $('auth').hidden = true; show('auth-error', '');
    can = {control:!!d.can_control, power:!!d.can_power};
    $('lock').classList.toggle('off', !can.control); $('power').classList.toggle('off', !can.power);
    show('p-cpu-sub', d.threads ? d.threads + ' threads' : '');
    online(true); refresh();
  }
  let can = {control:false, power:false}, checking = false, wait = 1000, retryAt = 0;
  async function check() {
    if (checking || pairing || !$('auth').hidden || Date.now() < retryAt) return;
    checking = true; const mine = epoch;
    try {
      const r = await api('/api/session');
      if (mine !== epoch || pairing) return; // pairing finished meanwhile: this answer is old
      if (r.status === 401) unpaired();
      else if (r.ok) { wait = 1000; welcome(await r.json()); }
      else throw 0;
    } catch { online(false); retryAt = Date.now() + wait; wait = Math.min(wait * 2, 15000); }
    finally { checking = false; }
  }
  let pairing = false;
  async function pair(ticket) {
    if (pairing) return;
    if (!/^(?:[0-9]{8}|[0-9a-fA-F]{64})$/.test(ticket)) { show('auth-error', 'Enter the 8-digit code or full ticket.'); return; }
    pairing = true; epoch++;
    try {
      const r = await api('/api/pair', json({ticket}));
      if (!r.ok) { unpaired('Code incorrect, expired or already used. Generate a fresh code on the PC.'); return; }
      $('token-input').value = '';
      const s = await api('/api/session'); // what this PC allows
      if (!s.ok) { unpaired('Pairing accepted but the session cookie was not saved. Check your browser settings.'); return; }
      welcome(await s.json());
    } catch { $('auth').hidden = false; show('auth-error', 'Cannot reach POP. Check that the phone is on the same Wi-Fi.'); }
    finally { pairing = false; }
  }

  // ---- Live numbers (home and performance) ---------------------------------------
  let socket = null, asked = 0;
  const wantSocket = () => on('home') || on('perf');
  function stopSocket() { asked = 0; if (socket) { const s = socket; socket = null; s.close(); } }
  function metrics() {
    if (!wantSocket()) return stopSocket();
    if (!socket) {
      if (Date.now() < retryAt) return;
      const s = socket = new WebSocket('wss://' + location.host + '/api/ws');
      s.onopen = () => { if (socket === s) metrics(); };
      s.onmessage = e => { if (socket !== s) return; asked = 0; wait = 1000; online(true); try { render(JSON.parse(e.data)); } catch { s.close(); } };
      s.onclose = () => {
        if (socket !== s) return;
        socket = null; asked = 0; online(false); retryAt = Date.now() + wait; wait = Math.min(wait * 2, 15000);
        setTimeout(() => api('/api/session').catch(() => {}), 300); // notices a removed pairing
      };
      return;
    }
    if (socket.readyState !== WebSocket.OPEN) return;
    if (asked) { if (Date.now() - asked > 6000) socket.close(); return; }
    asked = Date.now(); socket.send('metrics');
  }
  function render(d) {
    const ram = d.ram_total_mib > 0 ? d.ram_used_mib / d.ram_total_mib * 100 : -1;
    for (const [id, v] of [['cpu',d.cpu],['ram',ram],['gpu',d.amd_gpu],['battery',d.battery]]) { show(id, percent(v)); fill($(id + '-bar'), v / 100); }
    show('temp', d.cpu_temp_available ? Math.round(d.cpu_temp) + '°C' : '--');
    show('down', rate(d.net_down_bps)); show('up', rate(d.net_up_bps));
    show('p-ram-sub', d.ram_total_mib > 0 ? (d.ram_used_mib / 1024).toFixed(1) + ' of ' + (d.ram_total_mib / 1024).toFixed(1) + ' GB' : '');
    for (const [id, v] of [['cpu',d.cpu],['ram',ram]]) {
      show('p-' + id, v < 0 ? '--' : String(Math.round(v)));
      const cols = $('p-' + id + '-grid').children, k = v > 0 ? Math.max(1, Math.round(v / 100 * cols.length)) : 0;
      for (let i = 0; i < cols.length; i++) if (cols[i].lit !== (i < k)) { cols[i].lit = i < k; for (const c of cols[i].children) c.className = i < k ? 'on' : ''; }
    }
  }

  // ---- Home: lock and confirmed power options -----------------------------------
  const menu = $('power-menu'), powerChoices = all('[data-power]');
  let sure = null, sureTimer = 0, askTimer = 0, preparing = false, confirming = false;
  function say(text, ms = 3000) { clearTimeout(askTimer); show('ask', text); if (text) askTimer = setTimeout(() => show('ask', ''), ms); }
  function disarm(message = '') {
    clearTimeout(sureTimer); sure = null;
    powerChoices.forEach(b => b.classList.remove('sure'));
    show('power-status', message);
  }
  function closePower() {
    disarm();
    if (menu.open) menu.close();
    $('power').setAttribute('aria-expanded', 'false');
  }
  $('power').addEventListener('click', () => {
    if (!paired || menu.open || confirming) return;
    disarm(can.power ? 'Choose an action' : 'Turn on power control on the PC');
    powerChoices.forEach(b => { b.disabled = !can.power; });
    menu.showModal();
    $('power').setAttribute('aria-expanded', 'true');
  });
  $('power-cancel').addEventListener('click', closePower);
  menu.addEventListener('cancel', e => { e.preventDefault(); closePower(); });
  menu.addEventListener('close', () => { if (!menu.open) { disarm(); $('power').setAttribute('aria-expanded', 'false'); } });
  menu.addEventListener('click', e => { if (e.target === menu) closePower(); });
  $('lock').addEventListener('click', async () => {
    closePower();
    if (!can.control) return say('Turn on controls on the PC');
    const r = await send('/api/action', {id:'lock'});
    say(r && r.ok ? 'Locked' : 'Could not lock');
  });
  powerChoices.forEach(button => button.addEventListener('click', async () => {
    if (!paired || !can.power || !menu.open || preparing || confirming) return;
    const action = button.dataset.power, label = action === 'shutdown' ? 'shut down' : 'reboot';
    if (sure?.action === action) {
      const age = Date.now() - sure.at;
      if (age <= 500) return; // a fast double tap is never confirmation
      if (age > 5000) { disarm('Confirmation expired. Choose an action again.'); return; } // timer may have paused
      const challenge = sure.challenge;
      confirming = true; closePower();
      try {
        const r = await send('/api/power/confirm', {action,challenge});
        say(r && r.ok ? (action === 'shutdown' ? 'Shutting down' : 'Rebooting') : 'Power action was refused', 8000);
      } finally { confirming = false; }
      return;
    }
    disarm('Preparing ' + label + '…');
    const pending = {action, at:Infinity};
    sure = pending; preparing = true;
    try {
      const r = await send('/api/power/prepare', {action});
      const data = r?.ok ? await r.json() : null;
      if (sure !== pending || !menu.open || !paired) return; // closed, hidden or unpaired during request
      if (typeof data?.challenge !== 'string' || !/^[0-9a-f]{64}$/i.test(data.challenge)) {
        disarm('Could not ask the PC'); return;
      }
      pending.at = Date.now(); pending.challenge = data.challenge;
      button.classList.add('sure');
      show('power-status', 'Tap ' + (action === 'shutdown' ? 'Shutdown' : 'Reboot') + ' again to confirm');
      sureTimer = setTimeout(() => disarm('Confirmation expired. Choose an action again.'), 5000);
    } catch {
      if (sure === pending) disarm('Could not ask the PC');
    } finally { preparing = false; }
  }));

  // ---- Workspaces ----------------------------------------------------------------
  const spaces = all('#spaces button'), launch = all('[data-action]');
  function desktop(d) {
    spaces.forEach((b, i) => {
      const w = d && d.workspaces.find(w => w.id === i + 1);
      b.className = d && d.active === i + 1 ? 'here' : w && w.windows ? 'used' : '';
      b.disabled = !d || !d.can_switch;
    });
    launch.forEach(b => { b.disabled = !d || !d.can_control; });
    const list = d ? d.windows : [], key = d ? JSON.stringify([d.can_control, list]) : 'off', root = $('windows');
    if (root.key === key) return;
    root.key = key;
    root.replaceChildren(...list.map(w => {
      const b = el('button', w.focused ? 'here' : '');
      b.append(el('i'), el('span', '', w.name || w.class), el('b', '', w.workspace > 0 ? String(w.workspace) : ''));
      b.addEventListener('click', async () => { await send('/api/focus', {id:w.id}); soon('/api/desktop'); });
      return b;
    }));
    if (!list.length) root.append(el('p', '', !d ? 'Desktop not available' : d.can_control ? 'Nothing open' : 'Turn on controls on the PC'));
  }
  const soon = (path, ms = 600) => { due[path] = Date.now() + ms; setTimeout(tick, ms + 20); };
  spaces.forEach((b, i) => b.addEventListener('click', async () => { await send('/api/workspace', {id:i + 1}); soon('/api/desktop'); }));
  launch.forEach(b => b.addEventListener('click', async () => {
    const r = await send('/api/action', {id:b.dataset.action});
    if (r && r.ok) { b.classList.add('sent'); setTimeout(() => b.classList.remove('sent'), 700); }
    soon('/api/desktop', 900);
  }));

  // ---- Today ------------------------------------------------------------------------
  function activity(d) {
    const s = d && d.screen, g = d && d.github;
    show('screen', s ? time(s.seconds) : '--');
    if (s) { const m = Math.floor(s.seconds / 60); number('today-screen', m >= 60 ? [[String(Math.floor(m / 60)),'h'],[String(m % 60).padStart(2,'0'),'m']] : [[String(m),'m']]); }
    else number('today-screen', [['--','']]);
    appRows($('today-apps'), s ? s.apps.map(a => ({name:a.name, part:a.seconds, text:time(a.seconds)})) : [], 22);
    number('today-streak', g && !g.stale ? [[g.days + (g.at_least ? '+' : ''), g.days === 1 ? 'day' : 'days']] : [['--','']]);
    show('year-note', !g ? 'No GitHub data on the PC' : g.stale ? 'Last update ' + g.as_of : 'Last 3 months');
    const [y, m, day] = (d && d.date || '').split('-').map(Number), week = y ? new Date(y, m - 1, day).getDay() : 6;
    all('#year u').forEach((u, w) => [...u.children].forEach((c, n) => {
      const ago = (12 - w) * 7 + week - n, v = g && g.recent ? g.recent[ago] || 0 : 0;
      c.className = ago < 0 ? 'none' : 'v' + Math.min(4, v) + (ago === 0 ? ' today' : '');
    }));
  }

  // ---- Performance: tap a side to open it -----------------------------------------
  const perf = $('perf');
  function openSide(id) {
    const now = perf.dataset.open === id ? '' : id;
    if (now) perf.dataset.open = now; else delete perf.dataset.open;
    for (const s of ['cpu','ram']) $('side-' + s).setAttribute('aria-expanded', String(s === now));
    if (now) { due['/api/usage/' + now] = 0; tick(); }
  }
  for (const s of ['cpu','ram']) $('side-' + s).addEventListener('click', () => openSide(s));
  const usage = id => d => {
    const text = id === 'cpu' ? v => v.toFixed(1) + '%' : size;
    appRows($('p-' + id + '-apps'), d ? [...d.apps, {name:'Others', value:d.others}].map(a => ({name:a.name, part:a.value, text:text(a.value)})) : [], 30);
  };

  // ---- Music -------------------------------------------------------------------------
  let song = null, lines = [], current = -1, sound = null, beat = 0;
  const place = () => song ? Math.min(song.length || Infinity, song.position + (song.playing ? (performance.now() - song.at) / 1000 : 0)) : 0;
  function media(d) {
    const n = d && d.now, key = n ? n.title + '\n' + n.artist : '';
    if (!song || song.key !== key) { lines = []; current = -1; $('lines').replaceChildren(); $('music').classList.remove('words'); due['/api/lyrics'] = 0; }
    song = n ? {key, playing:n.status === 'Playing', position:n.position || 0, timed:n.position != null, length:n.length || 0, at:performance.now()} : null;
    show('song', n ? n.title.replace(/\s*[([][^)\]]*[)\]]/g, '').trim() || n.title || n.player : 'Nothing playing'); show('artist', n ? n.artist : '');
    all('[data-media]').forEach(b => { b.disabled = !d || !d.can_control; });
    $('play').classList.toggle('playing', !!song && song.playing);
    progress();
    if (song && song.timed && n.title) pull('/api/lyrics', 3600e3, ['music'], words, 18000);
  }
  function words(d) {
    if (!d) { due['/api/lyrics'] = Date.now() + 60000; return; } // service unreachable: try again in a minute
    if (!song || d.title !== song.key.split('\n')[0]) { due['/api/lyrics'] = 0; return; }
    lines = d.lines; current = -1;
    $('lines').replaceChildren(...lines.map(l => el('p', '', l[1])));
    $('music').classList.toggle('words', lines.length > 0); progress();
  }
  function progress() {
    const at = place(), known = song && song.timed && song.length > 0;
    show('song-at', known ? clockTime(at) : ''); show('song-len', known ? clockTime(song.length) : '');
    fill($('song-bar'), known ? at / song.length : 0);
    if (!lines.length) return;
    let i = -1; while (i + 1 < lines.length && lines[i + 1][0] <= at + .15) i++;
    if (i === current) return;
    current = i; const list = $('lines').children;
    for (let j = 0; j < list.length; j++) list[j].className = j === i ? 'cur' : Math.abs(j - i) === 1 ? 'near' : '';
    const p = list[Math.max(0, i)];
    $('lines').style.transform = 'translateY(' + ($('lines').parentElement.clientHeight / 2 - p.offsetTop - p.offsetHeight / 2) + 'px)';
  }
  all('[data-media]').forEach(b => b.addEventListener('click', async () => {
    const r = await send('/api/media/action', {id:b.dataset.media});
    if (r && r.ok && song && b.id === 'play') { song.position = place(); song.at = performance.now(); song.playing = !song.playing; b.classList.toggle('playing', song.playing); }
    soon('/api/media', 800);
  }));
  const columns = [...$('sound').children];
  const level = (c, n) => { if (c.lit !== n) { c.lit = n; [...c.children].forEach((e, j) => { e.className = j < n ? 'on' : ''; }); } };
  function stopSound() {
    clearInterval(beat); if (sound) { const s = sound; sound = null; s.close(); }
    columns.forEach(c => level(c, 0));
  }
  $('sound').addEventListener('click', () => {
    if (sound) return stopSound();
    if (!on('music') || !can.control) return;
    const s = sound = new WebSocket('wss://' + location.host + '/api/spectrum');
    const ping = () => { if (sound === s && s.readyState === WebSocket.OPEN) s.send('spectrum'); };
    s.onopen = () => { ping(); beat = setInterval(ping, 2500); };
    s.onmessage = e => {
      if (sound !== s) return;
      try { const d = JSON.parse(e.data); if (!Array.isArray(d.bars)) throw 0; columns.forEach((c, i) => level(c, Math.round((d.bars[i] || 0) / 100 * 8))); } catch { stopSound(); }
    };
    s.onclose = () => { if (sound === s) stopSound(); };
  });

  // ---- One timer for everything; only the open page asks the PC ----------------------
  function tick() {
    if (!visible()) return;
    if (!paired) return void check();
    metrics();
    pull('/api/activity', page === 'home' ? 60000 : 30000, ['home','today'], activity);
    pull('/api/desktop', 2400, ['desktop'], desktop);
    pull('/api/media', 4900, ['music'], media);
    const open = perf.dataset.open;
    if (open) pull('/api/usage/' + open, open === 'cpu' ? 2400 : 4900, ['perf'], usage(open));
  }
  function refresh() {
    $('page-home').classList.toggle('live', visible() && page === 'home');
    if (!visible() || page !== 'music') stopSound();
    if (!wantSocket()) stopSocket();
    if (page !== 'home' || !visible()) closePower();
    stay(); tick();
  }
  setInterval(tick, 2500);
  setInterval(() => { if (on('music') && song && song.playing) progress(); }, 250);
  const deck = $('deck');
  let settle = 0;
  deck.addEventListener('scroll', () => {
    clearTimeout(settle);
    settle = setTimeout(() => {
      const p = names[Math.round(deck.scrollLeft / deck.clientWidth)];
      if (p && p !== page) { page = p; if (p !== 'home') due['/api/' + {desktop:'desktop',music:'media'}[p]] = 0; refresh(); }
    }, 80);
  }, {passive:true});

  // ---- Screen: size, clock, staying awake, and protecting the OLED ----------------------
  const root = document.documentElement.style;
  function fit() {
    const w = deck.clientWidth, h = deck.clientHeight;
    if (!w || !h) return;
    const scale = Math.min(w / 892, h / 412);
    root.setProperty('--s', String(scale));
    root.setProperty('--ex', Math.max(0, w / scale - 892) + 'px');
    root.setProperty('--ey', Math.max(0, h / scale - 412) + 'px');
    if (h > w) closePower();
    deck.scrollLeft = names.indexOf(page) * deck.clientWidth;
  }
  let minute = -1;
  function clock() {
    const d = new Date(); if (d.getMinutes() === minute) return;
    minute = d.getMinutes();
    const h = String(d.getHours()).padStart(2, '0'), m = String(minute).padStart(2, '0');
    show('hh', h); show('mm', m); all('.now').forEach(e => { e.textContent = h + ':' + m; });
    show('date', d.toLocaleDateString('en-GB', {weekday:'long'}) + ', ' + d.toLocaleDateString('en-GB', {day:'numeric',month:'long'}));
    // Nudge everything by a few pixels so a screen that is always on does not burn in.
    root.setProperty('--dx', [0,2,3,2,0,-2,-3,-2][minute % 8] + 'px'); root.setProperty('--dy', [0,1,0,-1][minute % 4] + 'px');
  }
  let awake = null;
  async function stay() {
    if (nativeWrapper || !navigator.wakeLock || awake || !visible() || !paired) return;
    try { awake = await navigator.wakeLock.request('screen'); awake.addEventListener('release', () => { awake = null; }); } catch { awake = null; }
  }
  async function toggleFullscreen() {
    if (nativeWrapper) { fit(); return; } // Android owns immersive mode
    try {
      if (document.fullscreenElement) {
        await document.exitFullscreen();
        try { screen.orientation.unlock?.(); } catch {}
      } else {
        if (!document.documentElement.requestFullscreen) throw Error('Fullscreen unavailable');
        await document.documentElement.requestFullscreen({navigationUI:'hide'});
        try { await screen.orientation.lock?.('landscape'); } catch {} // browser may not support locking
      }
    } catch { say('Fullscreen unavailable in this browser'); }
    fit();
  }
  all('#clock,.now').forEach(b => b.addEventListener('click', toggleFullscreen));
  $('connect').addEventListener('click', () => pair($('token-input').value.trim()));
  $('token-input').addEventListener('keydown', e => { if (e.key === 'Enter') pair(e.target.value.trim()); });
  addEventListener('resize', fit);
  window.visualViewport?.addEventListener('resize', fit);
  document.addEventListener('fullscreenchange', fit);
  document.addEventListener('visibilitychange', refresh);
  if (nativeWrapper) {
    addEventListener('pop-native-pause', () => { nativePaused = true; refresh(); });
    addEventListener('pop-native-resume', () => { nativePaused = false; fit(); refresh(); });
  }
  addEventListener('pagehide', () => { closePower(); stopSocket(); stopSound(); });
  addEventListener('pageshow', refresh);
  setInterval(clock, 1000); clock(); fit();
  const ticket = location.hash.slice(1);
  if (location.hash) history.replaceState(null, '', location.pathname);
  if (location.protocol !== 'https:') unpaired('POP needs its trusted HTTPS address.');
  else if (/^[0-9a-fA-F]{64}$/.test(ticket)) pair(ticket);
  else check();
  if (!nativeWrapper && isSecureContext && 'serviceWorker' in navigator) navigator.serviceWorker.register('/sw.js').catch(() => {});
})();
