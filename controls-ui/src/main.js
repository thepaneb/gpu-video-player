let baseUrl = localStorage.getItem('gpvp_baseUrl') || 'http://127.0.0.1:8765';
const $ = (id) => document.getElementById(id);
$('baseUrl').value = baseUrl;

function setBaseUrl() {
  baseUrl = $('baseUrl').value.replace(/\/$/, '');
  localStorage.setItem('gpvp_baseUrl', baseUrl);
  refresh();
}

async function api(path) {
  const url = baseUrl + path;
  const r = await fetch(url);
  if (!r.ok) throw new Error('http ' + r.status);
  const ct = r.headers.get('content-type') || '';
  return ct.includes('application/json') ? r.json() : r.text();
}

async function cmd(path) {
  try { await api(path); await refresh(); } catch (e) { setConn(false, e.message); }
}

function fmtTime(sec) {
  sec = Math.max(0, Math.floor(sec));
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  if (h > 0) return `${h}:${String(m).padStart(2,'0')}:${String(s).padStart(2,'0')}`;
  return `${m}:${String(s).padStart(2,'0')}`;
}

let durationMs = 0;
let seeking = false;

function setConn(ok, msg) {
  $('connStatus').textContent = ok ? `Conectado a ${baseUrl}` : `Desconectado (${msg || 'sem resposta'})`;
  $('connStatus').style.color = ok ? '#7fd89a' : '#d88';
}

async function refresh() {
  try {
    const s = await api('/api/status');
    setConn(true);
    $('state').textContent = s.paused ? 'Pausado' : 'Tocando';
    const cur = (s.pts_ms || 0) / 1000;
    const dur = (s.duration_ms || 0) / 1000;
    durationMs = s.duration_ms || 0;
    $('time').textContent = `${fmtTime(cur)} / ${fmtTime(dur)}`;
    $('curTime').textContent = fmtTime(cur);
    $('durTime').textContent = fmtTime(dur);
    $('leftMode').textContent = s.left || '—';
    $('rightMode').textContent = s.right || '—';
    $('playPause').textContent = s.paused ? '▶ Play' : '⏸ Pause';
    if (!seeking && durationMs > 0) {
      $('seek').value = Math.round(((s.pts_ms || 0) / durationMs) * 1000);
    }
    document.querySelectorAll('[data-mode]').forEach(btn => {
      btn.classList.toggle('active', String(btn.dataset.mode) === String(s.right_mode_index ?? -1));
    });
    if (typeof s.volume === 'number') $('volume').value = Math.round(s.volume * 100);
    if (typeof s.muted === 'boolean') $('muteBtn').textContent = s.muted ? '🔈 Ativar som' : '🔇 Mudo';
    if (typeof s.loop === 'boolean') $('loop').checked = s.loop;
    if (typeof s.speed === 'number') $('speed').value = String(s.speed);
  } catch (e) {
    setConn(false, e.message);
  }
}

document.addEventListener('click', (e) => {
  const btn = e.target.closest('[data-cmd]');
  if (btn) cmd(btn.dataset.cmd);
  const modeBtn = e.target.closest('[data-mode]');
  if (modeBtn) cmd(`/api/mode/${modeBtn.dataset.mode}`);
});

$('saveUrl').addEventListener('click', setBaseUrl);
$('seek').addEventListener('input', () => { seeking = true; });
$('seek').addEventListener('change', async () => {
  if (durationMs > 0) {
    const ms = Math.round(($('seek').value / 1000) * durationMs);
    await cmd(`/api/seek?ms=${ms}`);
  }
  seeking = false;
});
$('volume').addEventListener('input', async (e) => {
  const v = (e.target.value / 100).toFixed(2);
  try { await api(`/api/volume?v=${v}`); } catch {}
});
$('speed').addEventListener('change', async (e) => {
  try { await api(`/api/speed?v=${e.target.value}`); } catch {}
});
$('loop').addEventListener('change', async (e) => {
  try { await api(`/api/loop?on=${e.target.checked ? 1 : 0}`); } catch {}
});
$('targetRes').addEventListener('change', async (e) => {
  try { await api(`/api/target_height?h=${e.target.value}`); } catch {}
});
$('muteBtn').addEventListener('click', async (e) => { e.preventDefault(); e.stopPropagation(); await cmd('/api/mute'); });
$('openBtn').addEventListener('click', async () => {
  const p = $('openPath').value.trim();
  if (p) await cmd('/api/open?path=' + encodeURIComponent(p));
});
$('nextFile').addEventListener('click', async () => { await cmd('/api/next_file'); });
$('prevFile').addEventListener('click', async () => { await cmd('/api/prev_file'); });

setInterval(refresh, 700);
refresh();
