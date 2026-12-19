const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

// Cover art positions inside roblox-covers.webp for the featured games.
const FEATURED = {
  6516141723: { position: '0% 0%', color: '#694139' }, // DOORS
  2753915549: { position: '50% 0%', color: '#356a77' }, // Blox Fruits
  189707: { position: '100% 0%', color: '#445e50' }, // Natural Disaster Survival
  4924922222: { position: '0% 100%', color: '#536440' }, // Brookhaven RP
  1962086868: { position: '50% 100%', color: '#4b6095' }, // Tower of Hell
  920587237: { position: '100% 100%', color: '#6a6044' }, // Adopt Me!
};

const byId = (id) => document.getElementById(id);
const input = byId('game-search');
const clear = byId('clear-search');
const tutorial = byId('tutorial');
const serversDialog = byId('servers-dialog');
const panic = byId('panic-hop');
const toggle = byId('auto-kill');
const status = byId('status');
const gameCover = byId('game-cover');
const pinBtn = byId('pin-game');
const pickBtn = byId('pick-server');
const robloxSearch = byId('roblox-search');
const quickJoin = byId('quick-join');
const serverList = byId('server-list');

let game = null;
let hop = { enabled: false, placeId: null, serverId: null, autoKill: false };
let activeServerId = null;
let searchSeq = 0;
let searchTimer = null;
let noticeTimer = null;

const errorText = (err) => (typeof err === 'string' ? err : err?.message || String(err));

function formatPlayers(n) {
  const num = Number(n) || 0;
  if (num >= 1_000_000) return `${(num / 1_000_000).toFixed(1)}M`;
  if (num >= 1_000) return `${(num / 1_000).toFixed(1)}K`;
  return String(num);
}

function announce(notice = '') {
  status.textContent = notice || (game ? `Showing ${game.name}` : 'No matching game');
  status.classList.toggle('sr-only', !notice);
  clearTimeout(noticeTimer);
  if (notice) noticeTimer = setTimeout(() => announce(), 4500);
}

/* ---------------- Search ---------------- */

function updateNoGameLink() {
  const term = input.value.trim();
  robloxSearch.href = `https://www.roblox.com/discover/?Keyword=${encodeURIComponent(term)}`;
}

function renderCover() {
  gameCover.replaceChildren();
  gameCover.classList.remove('has-icon', 'plain');

  if (!game) return;

  const featured = FEATURED[game.placeId];
  if (featured) {
    gameCover.style.setProperty('--cover-position', featured.position);
    gameCover.style.setProperty('--cover-color', featured.color);
    gameCover.insertAdjacentHTML('beforeend', '<svg class="icon"><use href="#bolt" /></svg>');
  } else if (game.iconUrl) {
    gameCover.classList.add('has-icon');
    gameCover.style.setProperty('--cover-color', '#3a4436');
    const img = document.createElement('img');
    img.src = game.iconUrl;
    img.alt = '';
    img.referrerPolicy = 'no-referrer';
    gameCover.append(img);
  } else {
    gameCover.classList.add('plain');
    gameCover.style.setProperty('--cover-color', '#536344');
    gameCover.insertAdjacentHTML('beforeend', '<svg class="icon"><use href="#bolt" /></svg>');
  }
}

function renderSearchState() {
  const hasGame = Boolean(game);
  byId('game-result').hidden = !hasGame;
  byId('no-game').hidden = hasGame;
  panic.disabled = !hasGame;
  pinBtn.disabled = !hasGame;
  pickBtn.disabled = !hasGame;

  if (hasGame) {
    byId('game-title').textContent = game.name;
    renderCover();
  } else {
    updateNoGameLink();
  }
  renderHopState();
  announce();
}

async function searchFor(term) {
  const seq = ++searchSeq;
  const query = term.trim() || 'DOORS';

  try {
    const results = await invoke('omni_search', { query });
    if (seq !== searchSeq) return;
    const lower = term.trim().toLowerCase();
    game =
      (lower && results.find((g) => g.name.toLowerCase().includes(lower))) ||
      results[0] ||
      null;
    activeServerId = null;
    renderSearchState();
  } catch (err) {
    if (seq !== searchSeq) return;
    game = null;
    renderSearchState();
    announce(`Search failed: ${errorText(err)}`);
  }
}

function scheduleSearch() {
  clear.hidden = !input.value;
  byId('search-key').hidden = Boolean(input.value);
  updateNoGameLink();
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => searchFor(input.value), 300);
}

input.addEventListener('input', scheduleSearch);
input.addEventListener('keydown', (event) => {
  if (event.key === 'Enter') {
    event.preventDefault();
    clearTimeout(searchTimer);
    searchFor(input.value);
  }
});
clear.addEventListener('click', () => {
  input.value = '';
  clear.hidden = true;
  byId('search-key').hidden = false;
  input.focus();
  clearTimeout(searchTimer);
  searchFor('');
});

/* ---------------- Panic Hop + ghost killer ---------------- */

function isArmed() {
  return Boolean(hop.enabled && game && hop.placeId === game.placeId);
}

function renderHopState() {
  panic.setAttribute('aria-pressed', String(isArmed()));
  toggle.setAttribute('aria-checked', String(Boolean(hop.autoKill)));
}

async function toggleHop() {
  if (!game) return;
  try {
    if (isArmed()) {
      hop = await invoke('set_panic_hop', {
        enabled: false,
        placeId: null,
        serverId: null,
      });
      announce('Panic Hop off.');
    } else {
      hop = await invoke('set_panic_hop', {
        enabled: true,
        placeId: game.placeId,
        serverId: activeServerId,
      });
      announce(`Panic Hop armed for ${game.name}.`);
    }
    renderHopState();
  } catch (err) {
    announce(errorText(err));
  }
}

panic.addEventListener('click', toggleHop);

toggle.addEventListener('click', async () => {
  const next = toggle.getAttribute('aria-checked') !== 'true';
  toggle.setAttribute('aria-checked', String(next));
  try {
    hop = await invoke('set_auto_kill', { enabled: next });
    renderHopState();
    announce(next ? 'Auto-kill ghost Roblox on.' : 'Auto-kill ghost Roblox off.');
  } catch (err) {
    renderHopState();
    announce(errorText(err));
  }
});

/* ---------------- Pin to Desktop ---------------- */

pinBtn.addEventListener('click', async () => {
  if (!game) return;
  pinBtn.disabled = true;
  announce('Creating desktop shortcut…');
  try {
    const result = await invoke('create_shortcut', {
      placeId: game.placeId,
      name: game.name,
      iconUrl: game.iconUrl || null,
    });
    announce(`Shortcut saved: ${result.shortcutPath}`);
  } catch (err) {
    announce(`Shortcut failed: ${errorText(err)}`);
  } finally {
    pinBtn.disabled = !game;
  }
});

/* ---------------- Server picker ---------------- */

function renderServers(servers) {
  serverList.replaceChildren();
  if (!servers.length) {
    const empty = document.createElement('p');
    empty.className = 'server-empty';
    empty.textContent = 'No public servers available right now.';
    serverList.append(empty);
    return;
  }

  for (const server of servers) {
    const row = document.createElement('div');
    row.className = 'server-row';

    const info = document.createElement('div');
    const main = document.createElement('div');
    main.className = 'server-row-main';
    main.textContent = `${server.playing} / ${server.maxPlayers} players`;
    const sub = document.createElement('div');
    sub.className = 'server-row-sub';
    const ping = server.ping != null ? `${server.ping} ms` : '—';
    const fps = server.fps != null ? `${Math.round(server.fps)} fps` : '—';
    sub.textContent = `Ping ${ping} · ${fps}`;
    info.append(main, sub);

    const join = document.createElement('button');
    join.type = 'button';
    join.className = 'action primary';
    join.textContent = 'Join';
    join.addEventListener('click', () => joinGame(server.id));

    row.append(info, join);
    serverList.append(row);
  }
}

async function loadServers(placeId) {
  try {
    const page = await invoke('get_servers', { placeId, cursor: null });
    if (!game || game.placeId !== placeId) return;
    renderServers(page.servers || []);
  } catch (err) {
    serverList.replaceChildren();
    const empty = document.createElement('p');
    empty.className = 'server-empty';
    empty.textContent = `Could not load servers: ${errorText(err)}`;
    serverList.append(empty);
  }
}

function openServerPicker() {
  if (!game) return;
  byId('servers-game').textContent = game.name;
  byId('servers-meta').textContent = `${formatPlayers(game.players)} playing now`;
  quickJoin.disabled = false;
  serverList.replaceChildren();
  const loading = document.createElement('p');
  loading.className = 'server-loading';
  loading.textContent = 'Loading servers…';
  serverList.append(loading);
  serversDialog.showModal();
  loadServers(game.placeId);
}

async function joinGame(serverId) {
  if (!game) return;
  const placeId = game.placeId;
  try {
    await invoke('launch_game', { placeId, serverId: serverId || null });
    activeServerId = serverId || null;
    if (hop.enabled && hop.placeId === placeId) {
      hop = await invoke('set_panic_hop', {
        enabled: true,
        placeId,
        serverId: serverId || null,
      });
      renderHopState();
    }
    serversDialog.close();
    announce(serverId ? 'Joining server…' : 'Launching game…');
  } catch (err) {
    announce(`Launch failed: ${errorText(err)}`);
  }
}

pickBtn.addEventListener('click', openServerPicker);
quickJoin.addEventListener('click', () => joinGame(null));

/* ---------------- External links + tutorial ---------------- */

function openExternal(url) {
  invoke('open_external', { url }).catch((err) => announce(`Could not open link: ${errorText(err)}`));
}

for (const link of document.querySelectorAll('a[target="_blank"]')) {
  link.addEventListener('click', (event) => {
    event.preventDefault();
    openExternal(link.href);
  });
}

byId('open-tutorial').addEventListener('click', () => tutorial.showModal());

window.addEventListener('keydown', (event) => {
  if (event.repeat || event.ctrlKey || event.metaKey || event.altKey || tutorial.open || serversDialog.open)
    return;
  if (
    event.key === '/' &&
    !(event.target instanceof HTMLElement &&
      (event.target.matches('input, textarea, select') || event.target.isContentEditable))
  ) {
    event.preventDefault();
    input.focus();
  }
});

/* ---------------- Boot + Tauri events ---------------- */

async function init() {
  try {
    hop = await invoke('get_panic_hop');
  } catch {
    /* use defaults */
  }
  renderHopState();
  updateNoGameLink();
  await searchFor('DOORS');
  input.focus();

  await listen('toggle-panic-hop', () => toggleHop());
  await listen('panic-hop', (event) => {
    const payload = event.payload || {};
    announce(payload.message || (payload.ok ? 'Panic Hop triggered!' : 'Panic Hop failed.'));
  });
}

init();
