use crossbeam_channel::Sender;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

#[derive(Clone, Debug)]
pub enum ControlCmd {
    PlayPause,
    Seek(i64),
    SeekTo(u64),
    NextMode,
    PrevMode,
    ToggleLeft,
    SetMode(usize),
    Stop,
    ToggleMute,
    ToggleLoop,
    SetVolume(f32),
    SetSpeed(f32),
    ToggleFullscreen,
    OpenPath(String),
    NextFile,
    PrevFile,
    ToggleSubs,
    OpenSubs(String),
    SetTargetHeight(u32),
}

pub struct ControlState {
    pub paused: Arc<AtomicBool>,
    pub current_pts_ms: Arc<AtomicU64>,
    pub duration_ms: Arc<AtomicU64>,
    pub right_mode_name: Arc<Mutex<String>>,
    pub left_mode_name: Arc<Mutex<String>>,
    pub right_mode_index: Arc<AtomicU32>,
    pub volume: Arc<Mutex<f32>>, // 0.0..1.0
    pub muted: Arc<AtomicBool>,
    pub looping: Arc<AtomicBool>,
    pub speed: Arc<Mutex<f32>>,
}

pub fn start(cmd_tx: Sender<ControlCmd>, state: Arc<ControlState>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:8765")
        .or_else(|_| TcpListener::bind("127.0.0.1:0"))
        .expect("bind control server");
    let port = listener.local_addr().unwrap().port();
    thread::Builder::new().name("control-http".into()).spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/");
            let (status, content_type, body) = handle(path, &cmd_tx, &state);
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
                body.as_bytes().len(), body
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    }).unwrap();
    port
}

fn url_decode(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i+1..i+3]).unwrap_or(""), 16) {
                out.push(v); i += 3; continue;
            }
        }
        if b[i] == b'+' { out.push(b' '); i += 1; continue; }
        out.push(b[i]); i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn handle(path: &str, cmd_tx: &Sender<ControlCmd>, state: &ControlState) -> (&'static str, &'static str, String) {
    if path == "/" || path == "/index.html" {
        return ("200 OK", "text/html; charset=utf-8", html_page());
    }
    if path == "/api/status" {
        let paused = state.paused.load(Ordering::SeqCst);
        let pts = state.current_pts_ms.load(Ordering::SeqCst);
        let dur = state.duration_ms.load(Ordering::SeqCst);
        let right = state.right_mode_name.lock().unwrap().clone();
        let left = state.left_mode_name.lock().unwrap().clone();
        let right_mode_index = state.right_mode_index.load(Ordering::SeqCst);
        let vol = *state.volume.lock().unwrap();
        let muted = state.muted.load(Ordering::SeqCst);
        let looping = state.looping.load(Ordering::SeqCst);
        let speed = *state.speed.lock().unwrap();
        let body = format!(
            "{{\"paused\":{},\"pts_ms\":{},\"duration_ms\":{},\"right\":\"{}\",\"left\":\"{}\",\"right_mode_index\":{},\"volume\":{:.2},\"muted\":{},\"loop\":{},\"speed\":{:.2}}}",
            paused, pts, dur, right.replace('"', "'"), left.replace('"', "'"), right_mode_index, vol, muted, looping, speed
        );
        return ("200 OK", "application/json", body);
    }

    let (route, query) = path.split_once('?').unwrap_or((path, ""));
    let q = |k: &str| -> Option<String> {
        query.split('&').find_map(|p| {
            let (kk, vv) = p.split_once('=')?;
            if kk == k { Some(vv.to_string()) } else { None }
        })
    };

    let cmd = match route {
        "/api/playpause" => Some(ControlCmd::PlayPause),
        "/api/back10" => Some(ControlCmd::Seek(-10)),
        "/api/fwd10" => Some(ControlCmd::Seek(10)),
        "/api/seekrel" => q("d").and_then(|v| v.parse::<i64>().ok()).map(ControlCmd::Seek),
        "/api/seek" => q("ms").and_then(|v| v.parse::<u64>().ok()).map(ControlCmd::SeekTo),
        "/api/next" => Some(ControlCmd::NextMode),
        "/api/prev" => Some(ControlCmd::PrevMode),
        "/api/left" => Some(ControlCmd::ToggleLeft),
        "/api/stop" => Some(ControlCmd::Stop),
        "/api/mute" => Some(ControlCmd::ToggleMute),
        "/api/fullscreen" => Some(ControlCmd::ToggleFullscreen),
        "/api/loop" => q("on").map(|v| if v=="1"||v=="true" { state.looping.store(true, Ordering::SeqCst) } else { state.looping.store(false, Ordering::SeqCst) }).map(|_| ControlCmd::ToggleLoop), // handled below
        "/api/volume" => q("v").and_then(|v| v.parse::<f32>().ok()).map(|v| { let vv=v.clamp(0.0,1.0); *state.volume.lock().unwrap()=vv; ControlCmd::SetVolume(vv) }),
        "/api/speed" => q("v").and_then(|v| v.parse::<f32>().ok()).map(|v| { let vv=v.clamp(0.25,3.0); *state.speed.lock().unwrap()=vv; ControlCmd::SetSpeed(vv) }),
        "/api/open" => q("path").map(|p| ControlCmd::OpenPath(url_decode(&p))),
        "/api/next_file" => Some(ControlCmd::NextFile),
        "/api/prev_file" => Some(ControlCmd::PrevFile),
        "/api/subs" => Some(ControlCmd::ToggleSubs),
        "/api/subs/open" => q("path").map(|p| ControlCmd::OpenSubs(url_decode(&p))),
        "/api/target_height" => q("h").and_then(|v| v.parse::<u32>().ok()).map(ControlCmd::SetTargetHeight),
        _ if route.starts_with("/api/mode/") => route.trim_start_matches("/api/mode/").parse::<usize>().ok().map(ControlCmd::SetMode),
        _ => None,
    };

    // special: loop already set state
    if route == "/api/loop" {
        if let Some(on) = q("on") {
            state.looping.store(on=="1"||on=="true", Ordering::SeqCst);
            let _ = cmd_tx.send(ControlCmd::ToggleLoop);
            return ("200 OK", "application/json", "{\"ok\":true}".to_string());
        }
    }

    if let Some(c) = cmd {
        let _ = cmd_tx.send(c);
        return ("200 OK", "application/json", "{\"ok\":true}".to_string());
    }
    ("404 Not Found", "text/plain", "not found".to_string())
}



fn html_page() -> String {
    r##"<!doctype html><html lang="pt-br"><head><meta charset="utf-8"/><meta name="viewport" content="width=device-width,initial-scale=1"/>
<title>GPU Video Player - Controles</title>
<style>
:root{--bg:#0f1115;--panel:#171a21;--text:#eef2f8;--muted:#9aa6b2;--border:#2b3242;--accent:#4ea1ff;--green:#2f8f5b}
*{box-sizing:border-box}body{margin:0;font-family:Segoe UI,system-ui,sans-serif;background:var(--bg);color:var(--text)}
.app{max-width:1100px;margin:0 auto;padding:20px}.panel{background:var(--panel);border:1px solid var(--border);border-radius:14px;padding:16px;margin-bottom:14px}
h1{margin:0 0 6px 0} .sub{color:var(--muted);margin:0 0 14px 0}
.row{display:flex;gap:10px;flex-wrap:wrap;align-items:center;margin-bottom:10px}
.btn{background:#2a3140;color:var(--text);border:1px solid #3a4458;padding:10px 14px;border-radius:10px;cursor:pointer}
.btn:hover{filter:brightness(1.15)} .btn.primary{background:var(--green)}
.status{color:var(--muted);margin-bottom:10px} input[type=range]{width:100%}
.grid{display:grid;grid-template-columns:repeat(4,1fr);gap:10px;margin-bottom:10px}
.k{color:var(--muted);font-size:12px}.v{font-weight:600}
input[type=text]{background:#0c0e13;color:var(--text);border:1px solid var(--border);border-radius:8px;padding:10px 12px;flex:1}
</style></head><body><div class="app">
<h1>GPU Video Player</h1><p class="sub">Controles (CSS) — o vídeo roda na janela GPU</p>
<div class="panel">
  <div class="grid"><div><div class="k">Estado</div><div id="state" class="v">-</div></div><div><div class="k">Tempo</div><div id="time" class="v">0:00 / 0:00</div></div><div><div class="k">Original (esq.)</div><div id="left" class="v">-</div></div><div><div class="k">Upscaler (dir.)</div><div id="right" class="v">-</div></div></div>
  <input id="seek" type="range" min="0" max="1000" value="0"/>
  <div class="row" style="margin-top:10px">
    <button class="btn" onclick="cmd('/api/prev_file')">⏮</button>
    <button class="btn" onclick="cmd('/api/seekrel?d=-10')">⏪ 10s</button>
    <button class="btn primary" id="pp" onclick="cmd('/api/playpause')">⏯ Play/Pause</button>
    <button class="btn" onclick="cmd('/api/seekrel?d=10')">10s ⏩</button>
    <button class="btn" onclick="cmd('/api/next_file')">⏭</button>
    <button class="btn" onclick="cmd('/api/stop')">⏹</button>
    <button class="btn" onclick="cmd('/api/left')">◧ Original</button>
    <button class="btn" onclick="cmd('/api/subs')">CC</button>
    <button class="btn" onclick="cmd('/api/fullscreen')">⛶</button>
  </div>
  <div class="row"><input id="path" type="text" placeholder="Caminho do arquivo..."/><button class="btn" onclick="openPath()">Abrir</button></div>
  <div class="row"><label class="k">Volume <input id="vol" type="range" min="0" max="100" value="100" style="width:160px"/></label><button class="btn" onclick="cmd('/api/mute')">Mute</button><label class="k">Loop <input id="loop" type="checkbox"/></label><label class="k">Resolução alvo
<select id="res" onchange="setRes(this.value)" style="background:#0c0e13;color:#eef2f8;border:1px solid #2b3242;border-radius:8px;padding:8px">
<option value="0">Auto (janela)</option>
<option value="480">480p</option>
<option value="720">720p</option>
<option value="1080">1080p</option>
<option value="1440">1440p</option>
<option value="2160">2160p (4K)</option>
</select></label></div>
</div>
<div class="panel"><div class="row"><strong>Upscaler</strong><button class="btn" onclick="cmd('/api/prev')">◀</button><button class="btn" onclick="cmd('/api/next')">▶</button></div>
<div class="row" id="modes"></div></div>
<div class="status" id="conn">Desconectado</div>
</div>
<script>
const modes=['Nearest','Bilinear','Bicubic CR','Bicubic Mitchell','Bicubic B-Spline','Lanczos2','Lanczos3','Lanczos4','Hermite','Spline16','Spline36','Bilinear+Sharpen','Anime4K (lite)','xBR (lite)','FSR 1.0'];
const modesEl=document.getElementById('modes'); modes.forEach((n,i)=>{const b=document.createElement('button'); b.className='btn'; b.textContent=n; b.onclick=()=>cmd('/api/mode/'+i); b.id='m'+i; modesEl.appendChild(b);});
let dur=0,seeking=false;
async function cmd(p){try{await fetch(p); await refresh();}catch(e){}}
async function openPath(){const p=document.getElementById('path').value.trim(); if(p) await cmd('/api/open?path='+encodeURIComponent(p));}
async function setRes(h){try{await fetch('/api/target_height?h='+h);}catch(e){}}
async function refresh(){try{const r=await fetch('/api/status'); const s=await r.json(); document.getElementById('conn').textContent='Conectado'; document.getElementById('state').textContent=s.paused?'Pausado':'Tocando'; const cur=(s.pts_ms||0)/1000; dur=(s.duration_ms||0)/1000; document.getElementById('time').textContent=fmt(cur)+' / '+fmt(dur); document.getElementById('left').textContent=s.left; document.getElementById('right').textContent=s.right; if(!seeking&&dur>0) document.getElementById('seek').value=Math.round((cur/dur)*1000); modes.forEach((_,i)=>{const el=document.getElementById('m'+i); if(el) el.style.borderColor=(i==s.right_mode_index)?'#d39a3a':'#3a4458';}); document.getElementById('loop').checked=!!s.loop;}catch(e){document.getElementById('conn').textContent='Desconectado';}}
function fmt(sec){sec=Math.max(0,Math.floor(sec)); const m=Math.floor(sec/60),s=sec%60; return m+':'+String(s).padStart(2,'0');}
document.getElementById('seek').addEventListener('input',()=>seeking=true);
document.getElementById('seek').addEventListener('change',async(e)=>{if(dur>0){await cmd('/api/seek?ms='+Math.round((e.target.value/1000)*dur*1000));} seeking=false;});
document.getElementById('vol').addEventListener('input',async(e)=>{try{await fetch('/api/volume?v='+(e.target.value/100).toFixed(2));}catch{}});
document.getElementById('loop').addEventListener('change',async(e)=>{try{await fetch('/api/loop?on='+(e.target.checked?1:0));}catch{}});
setInterval(refresh,700); refresh();
</script></body></html>"##.to_string()
}
