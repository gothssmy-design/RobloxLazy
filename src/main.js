const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const ONBOARD_KEY = "roblox-lazy-onboarding-v1";

const state = {
  games: [],
  selected: null,
  selectedServerId: null,
  servers: null,
  serversCursor: null,
  serversLoading: false,
  hop: { enabled: false, placeId: null, serverId: null },
  onboardStep: 0,
};

const $ = (sel) => document.querySelector(sel);

const el = {
  onboarding: $("#onboarding"),
  slides: [...document.querySelectorAll(".slide")],
  dots: $("#dots"),
  skipBtn: $("#skip-btn"),
  nextBtn: $("#next-btn"),
  searchInput: $("#search-input"),
  searchBtn: $("#search-btn"),
  hopBtn: $("#hop-btn"),
  hopState: $("#hop-state"),
  cleanBtn: $("#clean-btn"),
  helpBtn: $("#help-btn"),
  status: $("#status"),
  results: $("#results"),
  detail: $("#detail"),
  logToggle: $("#log-toggle"),
  logPath: $("#log-path"),
  logPanel: $("#log-panel"),
  logContent: $("#log-content"),
  toast: $("#toast"),
};

let toastTimer = null;

/* ---------------- Helpers ---------------- */

function esc(value) {
  return String(value ?? "")
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}

function formatPlayers(n) {
  const num = Number(n) || 0;
  if (num >= 1_000_000) return `${(num / 1_000_000).toFixed(1)}M`;
  if (num >= 1_000) return `${(num / 1_000).toFixed(1)}K`;
  return String(num);
}

function setStatus(text) {
  el.status.textContent = text;
}

function toast(message, kind = "") {
  el.toast.textContent = message;
  el.toast.className = `toast show ${kind}`.trim();
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    el.toast.className = "toast";
  }, 3200);
}

function errorText(err) {
  if (typeof err === "string") return err;
  if (err && typeof err === "object" && "message" in err) return String(err.message);
  return String(err);
}

function placeholderIcon(label = "?") {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="300" height="188"><rect width="100%" height="100%" fill="#1c2230"/><text x="50%" y="54%" text-anchor="middle" fill="#55617a" font-family="sans-serif" font-size="42" font-weight="700">${esc(label)}</text></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/* ---------------- Onboarding ---------------- */

function renderOnboarding() {
  const total = el.slides.length;
  el.slides.forEach((slide, i) => {
    slide.classList.toggle("active", i === state.onboardStep);
  });
  el.dots.innerHTML = el.slides
    .map((_, i) => `<span class="dot ${i === state.onboardStep ? "active" : ""}"></span>`)
    .join("");
  el.nextBtn.textContent = state.onboardStep === total - 1 ? "Let's go" : "Next";
  el.skipBtn.style.visibility = state.onboardStep === total - 1 ? "hidden" : "visible";
}

function openOnboarding(step = 0) {
  state.onboardStep = step;
  el.onboarding.classList.remove("hidden");
  renderOnboarding();
}

function closeOnboarding() {
  el.onboarding.classList.add("hidden");
  try {
    localStorage.setItem(ONBOARD_KEY, "1");
  } catch {
    /* ignore storage errors */
  }
}

el.nextBtn.addEventListener("click", () => {
  if (state.onboardStep >= el.slides.length - 1) {
    closeOnboarding();
  } else {
    state.onboardStep += 1;
    renderOnboarding();
  }
});

el.skipBtn.addEventListener("click", closeOnboarding);
el.helpBtn.addEventListener("click", () => openOnboarding(0));

/* ---------------- Search ---------------- */

function renderEmptyResults() {
  el.results.innerHTML = `
    <div class="empty">
      <strong>Find a game and jump in.</strong><br />
      Search by name above — try “DOORS”, “Blox Fruits” or “Natural Disaster”.
    </div>`;
}

function renderGames() {
  if (!state.games.length) {
    el.results.innerHTML = `
      <div class="empty">
        <strong>No games found.</strong><br />
        Try a different search term.
      </div>`;
    return;
  }

  el.results.innerHTML = state.games
    .map((game) => {
      const selected = state.selected?.placeId === game.placeId ? "selected" : "";
      const icon = game.iconUrl || placeholderIcon(game.name.slice(0, 1).toUpperCase());
      return `
        <article class="card ${selected}" data-place-id="${game.placeId}">
          <img class="card-thumb" src="${esc(icon)}" alt="" loading="lazy" />
          <div class="card-body">
            <div class="card-title">${esc(game.name)}</div>
            <div class="card-meta">
              <span>${esc(game.creator || "Roblox")}</span>
              <span class="card-players">● ${formatPlayers(game.players)}</span>
            </div>
          </div>
        </article>`;
    })
    .join("");

  el.results.querySelectorAll(".card").forEach((card) => {
    card.addEventListener("click", () => {
      const placeId = Number(card.dataset.placeId);
      const game = state.games.find((g) => g.placeId === placeId);
      if (game) selectGame(game);
    });
  });
}

async function search() {
  const query = el.searchInput.value.trim();
  if (!query) {
    el.searchInput.focus();
    return;
  }

  el.searchBtn.disabled = true;
  setStatus(`Searching for “${query}”…`);
  try {
    const games = await invoke("omni_search", { query });
    state.games = games;
    renderGames();
    setStatus(
      games.length
        ? `${games.length} result${games.length === 1 ? "" : "s"} for “${query}”. Click a game to see servers.`
        : `No results for “${query}”.`
    );
  } catch (err) {
    toast(`Search failed: ${errorText(err)}`, "bad");
    setStatus("Search failed. Check your connection and try again.");
  } finally {
    el.searchBtn.disabled = false;
  }
}

el.searchBtn.addEventListener("click", search);
el.searchInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") search();
});

/* ---------------- Game detail + servers ---------------- */

async function selectGame(game) {
  state.selected = game;
  state.selectedServerId = null;
  state.servers = null;
  state.serversCursor = null;
  renderGames();
  showDetailLoading();
  await loadServers(game.placeId);
}

function showDetailLoading() {
  const game = state.selected;
  el.detail.classList.remove("hidden");
  el.detail.innerHTML = `
    <div class="detail-head">
      <img class="detail-icon" src="${esc(game.iconUrl || placeholderIcon(game.name.slice(0, 1).toUpperCase()))}" alt="" />
      <div>
        <h3 class="detail-title">${esc(game.name)}</h3>
        <div class="detail-creator">by ${esc(game.creator || "Roblox")} · ${formatPlayers(game.players)} playing</div>
      </div>
      <button class="close-detail" id="close-detail" title="Close">×</button>
    </div>
    <p class="detail-desc">${esc(game.description || "No description.")}</p>
    <div class="detail-actions">
      <button class="btn primary" id="launch-game">▶ Launch Game</button>
      <button class="btn" id="make-shortcut">🖥️ Shortcut</button>
    </div>
    <div class="section-label">Public Servers</div>
    <div id="server-area" class="detail-empty">Loading servers…</div>`;

  $("#close-detail")?.addEventListener("click", closeDetail);
  $("#launch-game")?.addEventListener("click", () => launchGame(game.placeId, null));
  $("#make-shortcut")?.addEventListener("click", () => makeShortcut(game));
}

async function loadServers(placeId, append = false) {
  state.serversLoading = true;
  try {
    const page = await invoke("get_servers", {
      placeId,
      cursor: state.serversCursor || null,
    });
    if (state.selected?.placeId !== placeId) return;
    state.servers = append ? [...(state.servers || []), ...page.servers] : page.servers;
    state.serversCursor = page.nextCursor || null;
    renderServers();
    setStatus(
      `Selected “${state.selected.name}” — ${state.servers.length} public server${state.servers.length === 1 ? "" : "s"} found.`
    );
  } catch (err) {
    if (state.selected?.placeId !== placeId) return;
    state.servers = [];
    renderServers();
    const box = el.detail.querySelector("#server-area");
    if (box) {
      box.className = "detail-empty";
      box.textContent = `Could not load servers: ${errorText(err)}`;
    }
  } finally {
    state.serversLoading = false;
  }
}

function renderServers() {
  const servers = state.servers || [];
  const list = servers.length
    ? `<div class="server-list">
        ${servers
          .map((s) => {
            const selected = state.selectedServerId === s.id ? "selected" : "";
            const ping = s.ping != null ? `${s.ping} ms` : "—";
            const fps = s.fps != null ? `${Math.round(s.fps)} fps` : "—";
            return `
              <div class="server-row ${selected}" data-server-id="${esc(s.id)}">
                <div class="server-stats">
                  <span class="server-main">${s.playing} / ${s.maxPlayers} players</span>
                  <span class="server-sub">Ping ${ping} · ${fps}</span>
                </div>
                <button class="btn primary join-btn" data-server-id="${esc(s.id)}">Join</button>
              </div>`;
          })
          .join("")}
      </div>
      ${
        state.serversCursor
          ? `<button class="btn ghost small" id="more-servers" style="margin-top:8px">Load more servers</button>`
          : ""
      }`
    : `<div class="detail-empty">No public servers available right now.</div>`;

  const area = el.detail.querySelector("#server-area");
  if (!area) return;
  area.className = "";
  area.innerHTML = list;

  el.detail.querySelectorAll(".join-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.dataset.serverId;
      state.selectedServerId = id;
      el.detail.querySelectorAll(".server-row").forEach((row) => {
        row.classList.toggle("selected", row.dataset.serverId === id);
      });
      launchGame(state.selected.placeId, id);
    });
  });

  $("#more-servers")?.addEventListener("click", () => {
    if (!state.selected || state.serversLoading) return;
    loadServers(state.selected.placeId, true);
  });
}

function closeDetail() {
  state.selected = null;
  state.selectedServerId = null;
  state.servers = null;
  el.detail.classList.add("hidden");
  el.detail.innerHTML = "";
  renderGames();
}

/* ---------------- Actions ---------------- */

async function launchGame(placeId, serverId) {
  try {
    await invoke("launch_game", { placeId, serverId });
    toast(serverId ? "Launching server…" : "Launching game…", "good");
    setStatus(serverId ? `Joining server ${serverId.slice(0, 8)}…` : "Launching Roblox…");
    if (state.hop.enabled && state.selected) {
      const updated = await invoke("set_panic_hop", {
        enabled: true,
        placeId,
        serverId,
      });
      state.hop = updated;
      updateHopUi();
    }
  } catch (err) {
    toast(`Launch failed: ${errorText(err)}`, "bad");
  }
}

async function makeShortcut(game) {
  toast("Building shortcut and converting icon…");
  try {
    const result = await invoke("create_shortcut", {
      placeId: game.placeId,
      name: game.name,
      iconUrl: game.iconUrl || null,
    });
    toast(`Shortcut created: ${result.shortcutPath}`, "good");
    setStatus(
      `Shortcut saved to ${result.shortcutPath}${result.iconPath ? " (game icon converted to .ico)" : ""}`
    );
  } catch (err) {
    toast(`Shortcut failed: ${errorText(err)}`, "bad");
  }
}

function updateHopUi() {
  const on = !!state.hop.enabled;
  el.hopBtn.classList.toggle("active", on);
  el.hopState.textContent = on ? "ON" : "OFF";
  el.hopState.className = `badge ${on ? "on" : "off"}`;
}

async function toggleHop() {
  try {
    if (state.hop.enabled) {
      state.hop = await invoke("set_panic_hop", {
        enabled: false,
        placeId: null,
        serverId: null,
      });
      updateHopUi();
      toast("Panic Hop turned off.");
      return;
    }

    if (!state.selected) {
      toast("Open a game first so Panic Hop knows where to hop.", "bad");
      return;
    }

    state.hop = await invoke("set_panic_hop", {
      enabled: true,
      placeId: state.selected.placeId,
      serverId: state.selectedServerId || null,
    });
    updateHopUi();
    toast(
      `Panic Hop armed for “${state.selected.name}”${state.selectedServerId ? " (same server)" : ""}.`,
      "good"
    );
  } catch (err) {
    toast(errorText(err), "bad");
  }
}

el.hopBtn.addEventListener("click", toggleHop);

el.cleanBtn.addEventListener("click", async () => {
  el.cleanBtn.disabled = true;
  try {
    const message = await invoke("kill_ghost_exe");
    toast(message, "good");
    setStatus(message);
  } catch (err) {
    toast(`Cleanup failed: ${errorText(err)}`, "bad");
  } finally {
    el.cleanBtn.disabled = false;
  }
});

/* ---------------- Logs ---------------- */

async function refreshLogs() {
  try {
    const log = await invoke("get_log_tail", { lines: 80 });
    el.logPath.textContent = log.path;
    el.logContent.textContent = log.lines.join("\n") || "(log is empty)";
    el.logPanel.scrollTop = el.logPanel.scrollHeight;
  } catch (err) {
    el.logPath.textContent = "";
    el.logContent.textContent = errorText(err);
  }
}

el.logToggle.addEventListener("click", async () => {
  const opening = el.logPanel.classList.contains("hidden");
  el.logPanel.classList.toggle("hidden", !opening);
  if (opening) await refreshLogs();
});

/* ---------------- Tauri events ---------------- */

async function init() {
  renderEmptyResults();
  updateHopUi();

  try {
    const saved = await invoke("get_panic_hop");
    state.hop = saved;
    updateHopUi();
  } catch {
    /* ignore */
  }

  let seenOnboarding = false;
  try {
    seenOnboarding = localStorage.getItem(ONBOARD_KEY) === "1";
  } catch {
    /* ignore */
  }
  if (!seenOnboarding) openOnboarding(0);

  await listen("toggle-panic-hop", () => toggleHop());
  await listen("panic-hop", (event) => {
    const { ok, message } = event.payload || {};
    toast(message || (ok ? "Panic Hop triggered!" : "Panic Hop failed."), ok ? "good" : "bad");
    setStatus(message || "");
  });

  el.searchInput.focus();
}

init();
