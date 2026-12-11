"use strict";

const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const $ = (id) => document.getElementById(id);
let state = null;
let releases = [];
let wasRunning = false;

function show(el, on) { el.classList.toggle("hidden", !on); }
function showError(id, err) { const el = $(id); el.textContent = err ? String(err) : ""; show(el, !!err); }

// Tabs
document.querySelectorAll(".tab").forEach((b) => b.addEventListener("click", () => {
  document.querySelectorAll(".tab").forEach((t) => t.classList.toggle("active", t === b));
  document.querySelectorAll(".panel").forEach((p) => p.classList.toggle("active", p.id === "tab-" + b.dataset.tab));
  if (b.dataset.tab === "log") refreshStatus();
}));

function channelName(c) { return c === "amd" ? "AMD" : "NVIDIA"; }

async function loadState() {
  state = await invoke("get_state");
  $("build-line").textContent = state.build_line || (state.package_dir ? "BUILD.txt não encontrado" : "Escolha a pasta Larp");
  $("package-dir").textContent = state.package_dir || "não escolhida";
  $("game-dir").textContent = state.game_dir ? state.game_dir + (state.game_ok ? "" : "  (game_scarlett_master.exe não encontrado)") : "não escolhida";
  $("gpu").textContent = state.gpu || "não identificada";
  const note = $("channel-note");
  if (state.package_dir) {
    let t = "Pacote instalado: build " + channelName(state.channel) + ".";
    if (state.gpu_channel && state.gpu_channel !== state.channel) {
      t += " Sua placa é " + channelName(state.gpu_channel) + ": use o build " + channelName(state.gpu_channel) + ".";
      note.className = "error";
    } else {
      note.className = "muted";
    }
    note.textContent = t;
  } else {
    note.textContent = "";
  }
  $("play-summary").textContent = state.package_dir
    ? `Xbox Series ${state.series_s ? "S" : "X"} · ${state.frame_rate} fps · streaming ${state.stream_budget}` +
      (state.intro ? " · com abertura" : "") + (state.hdr ? " · HDR" : "")
    : "";
  $("installed").textContent = state.installed_tag
    ? `${state.installed_tag} (${channelName(state.channel)})`
    : state.build_line || "desconhecida";
  const f = $("settings-form");
  f.console.value = state.series_s ? "s" : "x";
  f.frame_rate.value = ["30", "40", "60"].includes(state.frame_rate) ? state.frame_rate : "60";
  f.stream_budget.value = state.stream_budget;
  f.intro.checked = state.intro;
  f.hdr.checked = state.hdr;
  f.mfg.checked = state.mfg;
  $("play").disabled = !(state.package_dir && state.game_ok);
  ["open-package", "pick-game"].forEach((id) => ($(id).disabled = !state.package_dir));
  $("open-game").disabled = !state.game_dir;
}

$("pick-package").addEventListener("click", async () => {
  try { await invoke("pick_package_dir"); showError("play-error", null); }
  catch (e) { showError("play-error", e); }
  await loadState();
});
$("pick-game").addEventListener("click", async () => {
  try { await invoke("pick_game_dir"); showError("play-error", null); }
  catch (e) { showError("play-error", e); }
  await loadState();
});
$("open-package").addEventListener("click", () => invoke("open_folder", { which: "package" }).catch((e) => showError("play-error", e)));
$("open-game").addEventListener("click", () => invoke("open_folder", { which: "game" }).catch((e) => showError("play-error", e)));
$("open-logs").addEventListener("click", () => invoke("open_folder", { which: "logs" }).catch(() => {}));

$("play").addEventListener("click", async () => {
  showError("play-error", null);
  try {
    await saveSettings();
  } catch (e) { showError("play-error", "Configurações: " + e); return; }
  try {
    await invoke("play");
    await refreshStatus();
  } catch (e) { showError("play-error", e); }
});
$("stop").addEventListener("click", async () => {
  if (!confirm("Encerrar o jogo agora? O que não foi salvo se perde.")) return;
  try { await invoke("stop"); } catch (e) { showError("play-error", e); }
  await refreshStatus();
});

// The settings apply as they change (and before Jogar): no choice is lost unsaved.
async function saveSettings() {
  const f = $("settings-form");
  showError("settings-error", null);
  await invoke("save_settings", {
    settings: {
      frame_rate: f.frame_rate.value,
      stream_budget: f.stream_budget.value.trim() || "default",
      series_s: f.console.value === "s",
      intro: f.intro.checked,
      hdr: f.hdr.checked,
      mfg: f.mfg.checked,
    },
  });
}
async function saveFromForm() {
  if (!state || !state.package_dir) return;
  show($("settings-saved"), false);
  try {
    await saveSettings();
    show($("settings-saved"), true);
    setTimeout(() => show($("settings-saved"), false), 2000);
    await loadState();
  } catch (e) { showError("settings-error", e); }
}
$("settings-form").addEventListener("submit", (ev) => { ev.preventDefault(); saveFromForm(); });
$("settings-form").addEventListener("change", saveFromForm);

// The game and its log
async function refreshStatus() {
  let s;
  try { s = await invoke("status"); } catch { return; }
  const st = $("play-state");
  st.textContent = s.running ? "Rodando" : "Parado";
  st.classList.toggle("on", s.running);
  show($("stop"), s.running);
  $("play").disabled = s.running || !(state && state.package_dir && state.game_ok);
  if (wasRunning && !s.running) loadState();
  wasRunning = s.running;
  if ($("tab-log").classList.contains("active")) {
    $("log-name").textContent = s.log_name || "Sem log ainda";
    const pre = $("log");
    if (pre.textContent !== s.log) {
      pre.textContent = s.log;
      if ($("log-follow").checked) pre.scrollTop = pre.scrollHeight;
    }
  }
}

// Updates
function fmtSize(n) { return n ? (n / 1048576).toFixed(0) + " MB" : ""; }
function fmtDate(iso) { try { return new Date(iso).toLocaleString("pt-BR"); } catch { return iso; } }

function renderReleases() {
  const box = $("releases");
  box.textContent = "";
  const mine = releases.filter((r) => !state || r.channel === state.channel);
  if (!mine.length) {
    const p = document.createElement("p");
    p.className = "muted";
    p.textContent = "Nenhum release " + channelName(state ? state.channel : "nvidia") + " encontrado.";
    box.appendChild(p);
    return;
  }
  const newest = mine[0];
  const hasNew = state && state.installed_tag && newest.tag !== state.installed_tag;
  show($("update-badge"), !!hasNew);
  for (const r of mine) {
    const current = state && r.tag === state.installed_tag;
    const card = document.createElement("div");
    card.className = "release" + (current ? " current" : "");
    const head = document.createElement("div");
    head.className = "row between";
    const left = document.createElement("div");
    const h = document.createElement("h3");
    h.textContent = r.name || r.tag;
    const meta = document.createElement("div");
    meta.className = "row";
    const tag = document.createElement("span");
    tag.className = "tag";
    tag.textContent = r.tag + " · " + fmtDate(r.published);
    meta.appendChild(tag);
    if (r.prerelease) { const p = document.createElement("span"); p.className = "pill pre"; p.textContent = "pré-release"; meta.appendChild(p); }
    if (current) { const p = document.createElement("span"); p.className = "pill cur"; p.textContent = "instalado"; meta.appendChild(p); }
    left.append(h, meta);
    const right = document.createElement("div");
    right.className = "row";
    const page = document.createElement("button");
    page.className = "ghost";
    page.textContent = "Página";
    page.addEventListener("click", () => invoke("open_url", { url: r.page }).catch((e) => showError("update-error", e)));
    right.appendChild(page);
    if (r.update) {
      const inst = document.createElement("button");
      inst.className = current ? "" : "primary";
      inst.textContent = (current ? "Reinstalar" : "Instalar") + " (" + fmtSize(r.update.size) + ")";
      inst.disabled = !r.update.digest;
      if (!r.update.digest) inst.title = "Sem SHA-256 no GitHub: não instalável pelo launcher";
      inst.addEventListener("click", () => install(r));
      right.appendChild(inst);
    }
    head.append(left, right);
    card.appendChild(head);
    if (r.notes) {
      const d = document.createElement("details");
      const sum = document.createElement("summary");
      sum.textContent = "Notas";
      const pre = document.createElement("pre");
      pre.textContent = r.notes;
      d.append(sum, pre);
      card.appendChild(d);
    }
    box.appendChild(card);
  }
}

async function checkUpdates() {
  showError("update-error", null);
  $("check").disabled = true;
  try {
    releases = await invoke("check_updates");
    renderReleases();
  } catch (e) { showError("update-error", e); }
  $("check").disabled = false;
}
$("check").addEventListener("click", checkUpdates);

async function install(r) {
  const msg = `Instalar ${r.tag}?\n\nBaixa o zip UPDATE (${fmtSize(r.update.size)}), confere o SHA-256 e substitui os arquivos da pasta Larp. ` +
    "Seus saves, cache, game-dir.txt, options.ini, user.env e controles ficam como estão; o larp.exe atual vai para bin\\larp.exe.before-update.bak.";
  if (!confirm(msg)) return;
  showError("update-error", null);
  show($("update-ok"), false);
  try { await invoke("install_update", { tag: r.tag }); }
  catch (e) { showError("update-error", e); return; }
  pollProgress();
}

async function pollProgress() {
  const p = await invoke("update_progress");
  show($("progress"), p.active);
  if (p.active) {
    const pct = p.total ? Math.min(100, (100 * p.done) / p.total) : 0;
    $("progress-stage").textContent = p.stage + (p.total ? ` — ${pct.toFixed(0)}%` : "");
    $("progress-fill").style.width = pct + "%";
    setTimeout(pollProgress, 400);
    return;
  }
  if (p.error) showError("update-error", p.error);
  if (p.finished) {
    $("update-ok").textContent = `${p.finished} instalado.`;
    show($("update-ok"), true);
  }
  await loadState();
  renderReleases();
}

(async function start() {
  try { await loadState(); } catch (e) { showError("play-error", e); }
  await refreshStatus();
  setInterval(refreshStatus, 1000);
  checkUpdates();
})();
