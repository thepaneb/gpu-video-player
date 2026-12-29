mod audio_out;
mod bmp;
mod control_server;
mod decoder;
mod renderer;
mod subtitle;

use anyhow::{Context, Result};
use clap::Parser;
use renderer::{Gpu, UpscaleMode};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, Event, KeyEvent, MouseButton, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::WindowBuilder;

#[derive(Parser, Debug)]
#[command(name = "gpu-video-player", about = "GPU video player with FFmpeg decoders and upscaling")]
struct Args {
    /// Path to a media file (video/audio). All decoders available in your FFmpeg build are supported.
    input: PathBuf,
    /// Hardware decode: auto, none, d3d11va, dxva2 (best-effort; falls back to software)
    #[arg(long, default_value = "auto")]
    hwaccel: String,
    /// Capture a single frame to BMP and exit (for evidence)
    #[arg(long)]
    capture_out: Option<PathBuf>,
    /// Capture mode name (e.g. Fsr1, Lanczos3)
    #[arg(long, default_value = "Bilinear")]
    capture_mode: String,
    /// Capture at this PTS (ms)
    #[arg(long, default_value_t = 1000u64)]
    capture_at_ms: u64,
    /// Vsync: on/off
    #[arg(long, default_value = "on")]
    vsync: String,
    /// Write per-frame metrics CSV
    #[arg(long)]
    metrics_csv: Option<PathBuf>,
    /// Write A/V delta CSV
    #[arg(long)]
    av_log: Option<PathBuf>,
    /// Capture single mode full-frame (no split/UI)
    #[arg(long, default_value_t = false)]
    capture_single: bool,
    #[arg(long, default_value_t = 1920u32)]
    capture_width: u32,
    #[arg(long, default_value_t = 1080u32)]
    capture_height: u32,
    /// Capture at decoded frame index (0-based). If set, overrides capture_at_ms.
    #[arg(long)]
    capture_frame: Option<u64>,
}

#[derive(Clone, Copy)]
struct Button {
    label: &'static str,
    x: f32, y: f32, w: f32, h: f32, // normalized 0..1
    action: Action,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action { PlayPause, Back10, Fwd10, PrevMode, NextMode, CycleLeft, None }

fn build_buttons() -> Vec<Button> {
    let y = 0.895f32;
    let h = 0.075f32;
    vec![
        Button { label: "<< 10s", x: 0.01, y, w: 0.10, h, action: Action::Back10 },
        Button { label: "Play/Pause", x: 0.12, y, w: 0.13, h, action: Action::PlayPause },
        Button { label: "10s >>", x: 0.26, y, w: 0.10, h, action: Action::Fwd10 },
        Button { label: "< Mode", x: 0.40, y, w: 0.10, h, action: Action::PrevMode },
        Button { label: "Mode >", x: 0.51, y, w: 0.10, h, action: Action::NextMode },
        Button { label: "L:Original", x: 0.66, y, w: 0.12, h, action: Action::CycleLeft },
    ]
}

fn button_rects(btns: &[Button], _win_w: f32, _win_h: f32, hover: Option<Action>) -> Vec<([f32;4],[f32;4])> {
    let mut rects = Vec::new();
    // bar background
    rects.push(([0.0, 0.86, 1.0, 0.14], [0.08,0.09,0.11,0.98]));
    // top border of bar
    rects.push(([0.0, 0.86, 1.0, 0.003], [0.40,0.45,0.55,1.0]));
    for b in btns {
        let hovered = hover == Some(b.action);
        let base = match b.action {
            Action::PlayPause => [0.18, 0.50, 0.24, 1.0],
            Action::Back10 | Action::Fwd10 => [0.22, 0.24, 0.32, 1.0],
            Action::PrevMode | Action::NextMode => [0.45, 0.28, 0.16, 1.0],
            Action::CycleLeft => [0.18, 0.34, 0.42, 1.0],
            Action::None => [0.2,0.2,0.2,1.0],
        };
        let color = if hovered { [ (base[0]+0.12f32).min(1.0f32), (base[1]+0.12f32).min(1.0f32), (base[2]+0.12f32).min(1.0f32), 1.0f32 ] } else { base };
        // border
        rects.push(([b.x-0.0015, b.y-0.002, b.w+0.003, b.h+0.004], [0.85,0.85,0.90,0.9]));
        rects.push(([b.x, b.y, b.w, b.h], color));
        // label
        let text_color = [1.0, 1.0, 1.0, 1.0];
        let char_h = b.h * 0.38;
        let char_w = char_h * 0.33;
        let text_w = b.label.len() as f32 * char_w * 0.85;
        let tx = b.x + (b.w - text_w).max(0.0) * 0.5;
        let ty = b.y + (b.h - char_h) * 0.5;
        push_text(&mut rects, b.label, tx, ty, char_w, char_h, text_color);
    }
    // divider line in video area
    rects.push(([0.499, 0.0, 0.002, 0.86], [1.0, 0.85, 0.2, 0.95]));
    // labels "ORIGINAL" / "UPSCALE" areas (small tags)
    rects
}

fn push_text(rects: &mut Vec<([f32;4],[f32;4])>, text: &str, x: f32, y: f32, cw: f32, ch: f32, color: [f32;4]) {
    let mut cx = x;
    for chc in text.chars() {
        if let Some(rows) = glyph5x7(chc) {
            let px = cw / 5.0;
            let py = ch / 7.0;
            for (row_i, row) in rows.iter().enumerate() {
                for col in 0..5 {
                    if (row >> (4-col)) & 1 == 1 {
                        rects.push(([cx + col as f32 * px, y + row_i as f32 * py, px, py], color));
                    }
                }
            }
        }
        cx += cw * 0.85;
    }
}

fn glyph5x7(c: char) -> Option<[u8;7]> {
    Some(match c {
        'A' => [0b01110,0b10001,0b10001,0b11111,0b10001,0b10001,0b10001],
        'B' => [0b11110,0b10001,0b11110,0b10001,0b10001,0b10001,0b11110],
        'C' => [0b01110,0b10001,0b10000,0b10000,0b10000,0b10001,0b01110],
        'D' => [0b11110,0b10001,0b10001,0b10001,0b10001,0b10001,0b11110],
        'E' => [0b11111,0b10000,0b11110,0b10000,0b10000,0b10000,0b11111],
        'F' => [0b11111,0b10000,0b11110,0b10000,0b10000,0b10000,0b10000],
        'G' => [0b01110,0b10001,0b10000,0b10111,0b10001,0b10001,0b01110],
        'H' => [0b10001,0b10001,0b11111,0b10001,0b10001,0b10001,0b10001],
        'I' => [0b01110,0b00100,0b00100,0b00100,0b00100,0b00100,0b01110],
        'L' => [0b10000,0b10000,0b10000,0b10000,0b10000,0b10000,0b11111],
        'M' => [0b10001,0b11011,0b10101,0b10101,0b10001,0b10001,0b10001],
        'N' => [0b10001,0b11001,0b10101,0b10011,0b10001,0b10001,0b10001],
        'O' => [0b01110,0b10001,0b10001,0b10001,0b10001,0b10001,0b01110],
        'P' => [0b11110,0b10001,0b10001,0b11110,0b10000,0b10000,0b10000],
        'R' => [0b11110,0b10001,0b10001,0b11110,0b10100,0b10010,0b10001],
        'S' => [0b01111,0b10000,0b10000,0b01110,0b00001,0b00001,0b11110],
        'T' => [0b11111,0b00100,0b00100,0b00100,0b00100,0b00100,0b00100],
        'U' => [0b10001,0b10001,0b10001,0b10001,0b10001,0b10001,0b01110],
        'V' => [0b10001,0b10001,0b10001,0b10001,0b10001,0b01010,0b00100],
        'W' => [0b10001,0b10001,0b10001,0b10101,0b10101,0b11011,0b10001],
        'X' => [0b10001,0b01010,0b00100,0b00100,0b00100,0b01010,0b10001],
        'Y' => [0b10001,0b01010,0b00100,0b00100,0b00100,0b00100,0b00100],
        'a' => [0b00000,0b00000,0b01110,0b00001,0b01111,0b10001,0b01111],
        'c' => [0b00000,0b00000,0b01110,0b10000,0b10000,0b10001,0b01110],
        'd' => [0b00001,0b00001,0b01111,0b10001,0b10001,0b10001,0b01111],
        'e' => [0b00000,0b00000,0b01110,0b10001,0b11111,0b10000,0b01110],
        'i' => [0b00100,0b00000,0b01100,0b00100,0b00100,0b00100,0b01110],
        'l' => [0b01100,0b00100,0b00100,0b00100,0b00100,0b00100,0b01110],
        'n' => [0b00000,0b00000,0b10110,0b11001,0b10001,0b10001,0b10001],
        'o' => [0b00000,0b00000,0b01110,0b10001,0b10001,0b10001,0b01110],
        'r' => [0b00000,0b00000,0b10110,0b11001,0b10000,0b10000,0b10000],
        's' => [0b00000,0b00000,0b01111,0b10000,0b01110,0b00001,0b11110],
        't' => [0b01000,0b01000,0b11100,0b01000,0b01000,0b01001,0b00110],
        'u' => [0b00000,0b00000,0b10001,0b10001,0b10001,0b10011,0b01101],
        'y' => [0b00000,0b00000,0b10001,0b10001,0b01111,0b00001,0b01110],
        ' ' => [0b00000,0b00000,0b00000,0b00000,0b00000,0b00000,0b00000],
        '<' => [0b00010,0b00100,0b01000,0b10000,0b01000,0b00100,0b00010],
        '>' => [0b01000,0b00100,0b00010,0b00001,0b00010,0b00100,0b01000],
        '/' => [0b00001,0b00010,0b00010,0b00100,0b01000,0b01000,0b10000],
        ':' => [0b00000,0b00100,0b00100,0b00000,0b00100,0b00100,0b00000],
        '-' => [0b00000,0b00000,0b00000,0b11111,0b00000,0b00000,0b00000],
        '0' => [0b01110,0b10001,0b10011,0b10101,0b11001,0b10001,0b01110],
        '1' => [0b00100,0b01100,0b00100,0b00100,0b00100,0b00100,0b01110],
        '2' => [0b01110,0b10001,0b00001,0b00110,0b01000,0b10000,0b11111],
        '3' => [0b11110,0b00001,0b00001,0b01110,0b00001,0b00001,0b11110],
        '4' => [0b00010,0b00110,0b01010,0b10010,0b11111,0b00010,0b00010],
        '5' => [0b11111,0b10000,0b11110,0b00001,0b00001,0b10001,0b01110],
        '6' => [0b01110,0b10000,0b11110,0b10001,0b10001,0b10001,0b01110],
        '7' => [0b11111,0b00001,0b00010,0b00100,0b01000,0b01000,0b01000],
        '8' => [0b01110,0b10001,0b10001,0b01110,0b10001,0b10001,0b01110],
        '9' => [0b01110,0b10001,0b10001,0b01111,0b00001,0b00001,0b01110],
        _ => [0b00000,0b00000,0b00000,0b00000,0b00000,0b00000,0b00000],
    })
}

fn hit_test(btns: &[Button], nx: f32, ny: f32) -> Option<Action> {
    for b in btns {
        if nx >= b.x && nx <= b.x + b.w && ny >= b.y && ny <= b.y + b.h {
            return Some(b.action);
        }
    }
    None
}

fn build_playlist(path: &std::path::Path) -> Vec<std::path::PathBuf> {
    let exts = ["mp4","mkv","avi","mov","webm","wmv","m4v","flv","mpg","mpeg","ts","m2ts","mp3","aac","wav","flac","ogg","opus"];
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));
    let mut items: Vec<std::path::PathBuf> = std::fs::read_dir(dir).ok().into_iter().flat_map(|rd| rd.flatten()).map(|e| e.path()).filter(|p| {
        p.extension().and_then(|e| e.to_str()).map(|e| exts.iter().any(|x| x.eq_ignore_ascii_case(e))).unwrap_or(false)
    }).collect();
    items.sort();
    if items.is_empty() { vec![path.to_path_buf()] } else { items }
}

fn main() -> Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn")).init();
    let args = Args::parse();
    if !args.input.exists() {
        anyhow::bail!("input file not found: {}", args.input.display());
    }

    let hwaccel = args.hwaccel.clone();
    let mut dec = decoder::start(&args.input, &hwaccel).context("start decoder")?;
    let mut playlist: Vec<std::path::PathBuf> = build_playlist(&args.input);
    let mut playlist_idx: usize = playlist.iter().position(|p| p == &args.input).unwrap_or(0);
    let hwaccel = args.hwaccel.clone();
    let mut subtitles = subtitle::find_srt_for_video(&args.input).map(|p| subtitle::load_srt(&p)).unwrap_or_default();
    let mut subs_enabled = true;
    let mut target_height: u32 = 0; // 0 = auto
    let mut applied_target_height: u32 = 0;
    if !subtitles.is_empty() { eprintln!("Subtitles loaded: {} cues", subtitles.len()); }
    log::info!("media: video='{}' ({}x{}), audio='{}', duration={:?}", dec.info.video_codec, dec.info.width, dec.info.height, dec.info.audio_codec, dec.info.duration_sec);
    eprintln!("Decoders: video={}, audio={}", dec.info.video_codec, dec.info.audio_codec);
    eprintln!("Controls: Space=pause/resume | Left/Right=seek ±10s | Up/Down=cycle right upscaler | 1-9,0 select | Q/Esc=quit");
    eprintln!("Side-by-side: LEFT=baseline (Bilinear) | RIGHT=selected upscaler (clicável na barra inferior)");

    let event_loop = EventLoop::new()?;
    let init_w = (dec.info.width.max(480) * 2).max(1100);
    let init_h = (dec.info.height.max(360) as f32 * 1.18) as u32 + 100; // extra for control bar
    let window = Arc::new(
        WindowBuilder::new()
            .with_title("gpu-video-player")
            .with_inner_size(PhysicalSize::new(init_w, init_h))
            .build(&event_loop)?,
    );

    let vsync = args.vsync.to_lowercase() != "off";
    let mut gpu = pollster::block_on(Gpu::new(window.clone(), init_w, init_h, vsync))?;
    let mut right_mode = UpscaleMode::Lanczos2;
    let mut left_mode = UpscaleMode::Nearest; // original (pixels crus)
    let mut audio = if dec.info.has_audio { audio_out::AudioOut::new().ok() } else { None };
    if dec.info.has_audio && audio.is_none() { log::warn!("audio output unavailable, continuing without audio"); }

    // CSS control bar (separate window via browser/WebView2)
    let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded::<control_server::ControlCmd>();
    let control_state = Arc::new(control_server::ControlState {
        paused: dec.paused.clone(),
        current_pts_ms: dec.current_pts_ms.clone(),
        duration_ms: Arc::new(std::sync::atomic::AtomicU64::new(dec.info.duration_sec.map(|d| (d * 1000.0) as u64).unwrap_or(0))),
        right_mode_name: Arc::new(std::sync::Mutex::new(right_mode.name().to_string())),
        left_mode_name: Arc::new(std::sync::Mutex::new(left_mode.name().to_string())),
        right_mode_index: Arc::new(std::sync::atomic::AtomicU32::new(5)),
        volume: Arc::new(std::sync::Mutex::new(1.0f32)),
        muted: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        looping: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        speed: Arc::new(std::sync::Mutex::new(1.0f32)),
    });
    let control_port = control_server::start(cmd_tx, control_state.clone());
    let control_url = format!("http://127.0.0.1:{}/", control_port);
        eprintln!("Control bar (Tauri/CSS): {}", control_url);
    // Abre o controle Tauri (se existir) junto com o player (não no modo captura)
    if args.capture_out.is_none() {
        let already_running = std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq controls-ui.exe", "/NH"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("controls-ui.exe"))
            .unwrap_or(false);
        if !already_running {
            let tauri_exe = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("controls-ui").join("src-tauri").join("target").join("release").join("controls-ui.exe");
            if tauri_exe.exists() {
                let _ = std::process::Command::new(&tauri_exe).spawn();
            } else {
                let _ = std::process::Command::new("cmd").args(["/C", "start", "", &control_url]).spawn();
            }
        }
    }

    let mut last_frame: Option<decoder::VideoFrame> = None;
    let mut last_present = Instant::now();
    let mut frame_count: u32 = 0;
    let mut fps_timer = Instant::now();
    let mut fps: f32 = 0.0;
    let mut frame_times_ms: Vec<f64> = Vec::new();
    let mut paused = false;
    let mut metrics_csv = args.metrics_csv.as_ref().map(|p| std::fs::File::create(p).expect("metrics csv"));
    if let Some(f) = metrics_csv.as_mut() { use std::io::Write; let _ = writeln!(f, "frame,pts_ms,audio_clock_ms,delta_ms,upload_ms,render_ms,total_ms"); }
    let mut av_log = args.av_log.as_ref().map(|p| std::fs::File::create(p).expect("av log"));
    if let Some(f) = av_log.as_mut() { use std::io::Write; let _ = writeln!(f, "t_wall_ms,pts_ms,audio_clock_ms,delta_ms,paused"); }
    let mut frame_idx: u64 = 0;
    let mut video_frame_idx: u64 = 0;
    let t_start = Instant::now();
    let mut cursor_pos: (f32, f32) = (0.0, 0.0);
    let buttons = build_buttons();

    let update_title = |window: &winit::window::Window, paused: bool, left: UpscaleMode, right: UpscaleMode, vw: u32, vh: u32, out_w: u32, out_h: u32, fps: f32| {
        let status = if paused { "PAUSED" } else { "PLAY" };
        window.set_title(&format!("gpu-video-player | {} | LEFT (original): {}  vs  RIGHT (upscale): {} | src {}x{} -> {}x{} | {:.1} fps", status, left.name(), right.name(), vw, vh, out_w, out_h, fps));
    };
    update_title(&window, paused, left_mode, right_mode, dec.info.width, dec.info.height, init_w, init_h, 0.0);

    event_loop.run(move |event, elwt| {
        elwt.set_control_flow(ControlFlow::Poll);
        match event {
            Event::WindowEvent { event: WindowEvent::DroppedFile(path), .. } => {
                if path.exists() {
                    if let Ok(new_dec) = decoder::start(&path, &hwaccel) {
                        dec.stop.store(true, Ordering::SeqCst);
                        dec = new_dec;
                        playlist = build_playlist(&path);
                        playlist_idx = playlist.iter().position(|x| x == &path).unwrap_or(0);
                        control_state.duration_ms.store(dec.info.duration_sec.map(|d| (d*1000.0) as u64).unwrap_or(0), Ordering::SeqCst);
                        if let Some(a) = audio.as_ref() { a.clear(); a.reset_clock(0); }
                        last_frame = None;
                        eprintln!("Opened: {}", path.display());
                    }
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                dec.stop.store(true, Ordering::SeqCst);
                elwt.exit();
            }
            Event::WindowEvent { event: WindowEvent::Resized(size), .. } => {
                gpu.resize(size.width, size.height);
                window.request_redraw();
            }
            Event::WindowEvent { event: WindowEvent::CursorMoved { position, .. }, .. } => {
                cursor_pos = (position.x as f32, position.y as f32);
            }
            Event::WindowEvent { event: WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. }, .. } => {
                let sz = window.inner_size();
                let (w, h) = (sz.width.max(1) as f32, sz.height.max(1) as f32);
                let nx = cursor_pos.0 / w;
                let ny = cursor_pos.1 / h;
                eprintln!("click nx={:.3} ny={:.3}", nx, ny);
                if let Some(action) = hit_test(&buttons, nx, ny) {
                    eprintln!("button action triggered");
                    apply_action(action, &mut paused, &mut left_mode, &mut right_mode, &dec, &audio);
                } else {
                    eprintln!("no button hit");
                }
            }
            Event::WindowEvent { event: WindowEvent::RedrawRequested, .. } => {
                // drain control commands (from CSS bar)
                while let Ok(cmd) = cmd_rx.try_recv() {
                    match cmd {
                        control_server::ControlCmd::PlayPause => { apply_action(Action::PlayPause, &mut paused, &mut left_mode, &mut right_mode, &dec, &audio); }
                        control_server::ControlCmd::Seek(d) => { seek_rel(&dec, &audio, d as f64); }
                        control_server::ControlCmd::SeekTo(ms) => { seek_to(&dec, &audio, ms); }
                        control_server::ControlCmd::NextMode => { apply_action(Action::NextMode, &mut paused, &mut left_mode, &mut right_mode, &dec, &audio); }
                        control_server::ControlCmd::PrevMode => { apply_action(Action::PrevMode, &mut paused, &mut left_mode, &mut right_mode, &dec, &audio); }
                        control_server::ControlCmd::ToggleLeft => { apply_action(Action::CycleLeft, &mut paused, &mut left_mode, &mut right_mode, &dec, &audio); }
                        control_server::ControlCmd::SetMode(i) => {
                            if let Some(m) = UpscaleMode::ALL.get(i) { right_mode = *m; eprintln!("Right upscaler: {}", right_mode.name()); }
                        }
                        control_server::ControlCmd::Stop => { seek_to(&dec, &audio, 0); paused = true; dec.paused.store(true, Ordering::SeqCst); }
                        control_server::ControlCmd::ToggleMute => { let m = !control_state.muted.load(Ordering::SeqCst); control_state.muted.store(m, Ordering::SeqCst); }
                        control_server::ControlCmd::ToggleLoop => { /* state already set */ }
                        control_server::ControlCmd::SetVolume(v) => { *control_state.volume.lock().unwrap() = v; }
                        control_server::ControlCmd::SetSpeed(v) => { *control_state.speed.lock().unwrap() = v; dec.speed_bits.store(v.to_bits(), std::sync::atomic::Ordering::SeqCst); }
                        control_server::ControlCmd::ToggleFullscreen => {
                            let is_fs = window.fullscreen().is_some();
                            window.set_fullscreen(if is_fs { None } else { Some(winit::window::Fullscreen::Borderless(None)) });
                        }
                        control_server::ControlCmd::OpenPath(path) => {
                            let p = std::path::PathBuf::from(path);
                            if p.exists() {
                                if let Ok(new_dec) = decoder::start(&p, &hwaccel) {
                                    dec.stop.store(true, Ordering::SeqCst);
                                    dec = new_dec;
                                    playlist = build_playlist(&p);
                                    playlist_idx = playlist.iter().position(|x| x == &p).unwrap_or(0);
                                    control_state.duration_ms.store(dec.info.duration_sec.map(|d| (d*1000.0) as u64).unwrap_or(0), Ordering::SeqCst);
                                    if let Some(a) = audio.as_ref() { a.clear(); a.reset_clock(0); }
                                    last_frame = None;
                                }
                            }
                        }
                        control_server::ControlCmd::NextFile => {
                            if !playlist.is_empty() {
                                playlist_idx = (playlist_idx + 1) % playlist.len();
                                let p = playlist[playlist_idx].clone();
                                if let Ok(new_dec) = decoder::start(&p, &hwaccel) {
                                    dec.stop.store(true, Ordering::SeqCst);
                                    dec = new_dec;
                                    control_state.duration_ms.store(dec.info.duration_sec.map(|d| (d*1000.0) as u64).unwrap_or(0), Ordering::SeqCst);
                                    if let Some(a) = audio.as_ref() { a.clear(); a.reset_clock(0); }
                                    last_frame = None;
                                    eprintln!("Opened: {}", p.display());
                                }
                            }
                        }
                        control_server::ControlCmd::PrevFile => {
                            if !playlist.is_empty() {
                                playlist_idx = if playlist_idx == 0 { playlist.len()-1 } else { playlist_idx - 1 };
                                let p = playlist[playlist_idx].clone();
                                if let Ok(new_dec) = decoder::start(&p, &hwaccel) {
                                    dec.stop.store(true, Ordering::SeqCst);
                                    dec = new_dec;
                                    control_state.duration_ms.store(dec.info.duration_sec.map(|d| (d*1000.0) as u64).unwrap_or(0), Ordering::SeqCst);
                                    if let Some(a) = audio.as_ref() { a.clear(); a.reset_clock(0); }
                                    last_frame = None;
                                    eprintln!("Opened: {}", p.display());
                                }
                            }
                        }
                        control_server::ControlCmd::ToggleSubs => { subs_enabled = !subs_enabled; eprintln!("Subtitles: {}", if subs_enabled {"on"} else {"off"}); }
                        control_server::ControlCmd::OpenSubs(path) => {
                            let sp = std::path::PathBuf::from(path);
                            if sp.exists() { subtitles = subtitle::load_srt(&sp); subs_enabled = true; eprintln!("Subtitles loaded: {} cues", subtitles.len()); }
                        }
                        control_server::ControlCmd::SetTargetHeight(h) => { target_height = h; eprintln!("Target height: {}", if h==0 {"auto".to_string()} else {format!("{}p",h)}); }
                    }
                    *control_state.right_mode_name.lock().unwrap() = right_mode.name().to_string();
                    *control_state.left_mode_name.lock().unwrap() = left_mode.name().to_string();
                    let idx = UpscaleMode::ALL.iter().position(|m| *m == right_mode).unwrap_or(0) as u32;
                    control_state.right_mode_index.store(idx, Ordering::SeqCst);
                }
                while let Ok(chunk) = dec.audio_rx.try_recv() {
                    if let Some(ref a) = audio {
                        let samples = resample_to_device(&chunk, a.channels, a.sample_rate);
                        a.push_samples(&samples);
                    }
                }
                let mut got_new = false;
                // Use audio clock as master when available
                let speed = { let v = *control_state.speed.lock().unwrap(); if v > 0.1 { v } else { 1.0 } };
                let master_ms = if let Some(ref a) = audio { a.clock_ms() as f64 * speed as f64 } else { dec.current_pts_ms.load(Ordering::SeqCst) as f64 };
                let mut best: Option<decoder::VideoFrame> = last_frame.take();
                while let Ok(frame) = dec.video_rx.try_recv() {
                    let pts_ms = frame.pts_sec * 1000.0;
                    if let Some(ref cur) = best {
                        let cur_ms = cur.pts_sec * 1000.0;
                        // prefer frame closest to master but not too far in future
                        let cur_ok = cur_ms <= master_ms + 40.0;
                        let new_ok = pts_ms <= master_ms + 40.0;
                        if (new_ok && !cur_ok) || (new_ok && pts_ms >= cur_ms) || (!cur_ok && pts_ms < cur_ms) {
                            best = Some(frame);
                        }
                    } else {
                        best = Some(frame);
                    }
                    got_new = true;
                }
                // if chosen frame is too far in future, keep it for next time
                if let Some(ref f) = best {
                    let pts_ms = f.pts_sec * 1000.0;
                    if pts_ms > master_ms + 80.0 && audio.is_some() {
                        // keep as last_frame but don't upload yet
                        last_frame = best;
                        got_new = false;
                    } else {
                        last_frame = best;
                    }
                } else {
                    last_frame = best;
                }
                if let Some(ref f) = last_frame {
                    if got_new { gpu.upload_frame(&f.rgba, f.width, f.height); video_frame_idx += 1; }
                }

                *control_state.right_mode_name.lock().unwrap() = right_mode.name().to_string();
                *control_state.left_mode_name.lock().unwrap() = left_mode.name().to_string();
                let bar_h = (gpu.size.1 as f32 * 0.14).max(64.0);
                let video_h = (gpu.size.1 as f32 - bar_h).max(1.0);
                let sz = window.inner_size();
                let (w, h) = (sz.width.max(1) as f32, sz.height.max(1) as f32);
                let hover = hit_test(&buttons, cursor_pos.0 / w, cursor_pos.1 / h);
                let mut ui_rects = button_rects(&buttons, w, h, hover);
                // subtitles overlay
                let pts_ms = dec.current_pts_ms.load(Ordering::SeqCst);
                if subs_enabled {
                if let Some(cue) = subtitle::active_cue(&subtitles, pts_ms) {
                    let text = cue.text.replace('\n', " ");
                    let char_h = 0.035f32;
                    let char_w = char_h * 0.33;
                    let text_w = text.chars().count() as f32 * char_w * 0.85;
                    let tx = (1.0 - text_w).max(0.0) * 0.5;
                    let ty = 0.78f32;
                    // background box
                    ui_rects.push(([tx - 0.01, ty - 0.01, text_w + 0.02, char_h + 0.02], [0.0, 0.0, 0.0, 0.55]));
                    push_text(&mut ui_rects, &text, tx, ty, char_w, char_h, [1.0, 1.0, 1.0, 1.0]);
                }
                }
                // target resolution (height, keep aspect)
                if target_height != applied_target_height {
                    applied_target_height = target_height;
                    if target_height > 0 {
                        let (sw, sh) = last_frame.as_ref().map(|f| (f.width, f.height)).unwrap_or((dec.info.width.max(16), dec.info.height.max(16)));
                        let aspect = sw as f32 / sh.max(1) as f32;
                        let h = target_height.max(144);
                        let w = ((h as f32 * aspect).round() as u32).max(256);
                        let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(w * 2, (h as f32 * 1.14) as u32 + 80));
                    }
                }
                let render_t0 = Instant::now();
                if let Some(ref cap_path) = args.capture_out {
                    let pts_ms_now = dec.current_pts_ms.load(Ordering::SeqCst);
                    let capture_ready = if let Some(cf) = args.capture_frame { video_frame_idx >= cf && got_new } else { pts_ms_now >= args.capture_at_ms };
                    if capture_ready && last_frame.is_some() {
                        let cap_mode = UpscaleMode::ALL.iter().copied().find(|m| m.name().to_lowercase().contains(&args.capture_mode.to_lowercase())).unwrap_or(UpscaleMode::Bilinear);
                        let cap_result = if args.capture_single {
                            gpu.render_single_capture(cap_mode, args.capture_width, args.capture_height)
                        } else {
                            gpu.render_split_ui_capture(UpscaleMode::Bilinear, cap_mode, video_h, &ui_rects)
                        };
                        match cap_result {
                            Ok(rgba) => {
                                let (w,h) = if args.capture_single { (args.capture_width, args.capture_height) } else { (gpu.size.0, gpu.size.1) };
                                if let Err(e) = crate::bmp::save_bmp_rgba(cap_path, w, h, &rgba) { eprintln!("capture save error: {e}"); }
                                else { eprintln!("Captured {} mode={} at {}ms video_frame_idx={}", cap_path.display(), cap_mode.name(), pts_ms_now, video_frame_idx); }
                                // debug: save source frame
                                if let Some(ref f) = last_frame {
                                    let mut src_path = cap_path.clone();
                                    src_path.set_extension("src.ppm");
                                    let _ = crate::bmp::save_bmp_rgba(&src_path, f.width, f.height, &f.rgba);
                                }
                            }
                            Err(e) => eprintln!("capture error: {e}"),
                        }
                        dec.stop.store(true, Ordering::SeqCst);
                        elwt.exit();
                        return;
                    }
                } else if let Err(e) = gpu.render_split_ui(left_mode, right_mode, video_h, &ui_rects) {
                    log::error!("render error: {e:#}");
                    dec.stop.store(true, Ordering::SeqCst);
                    elwt.exit();
                    return;
                }

                let render_ms = render_t0.elapsed().as_secs_f64() * 1000.0;
                let total_ms = render_ms; // includes render path; present is inside
                let audio_clock_ms = if let Some(ref a) = audio { a.clock_ms() as i64 } else { -1 };
                let pts_ms_now = dec.current_pts_ms.load(Ordering::SeqCst) as i64;
                let delta_ms = if audio_clock_ms >= 0 { pts_ms_now - audio_clock_ms } else { 0 };
                if let Some(f) = metrics_csv.as_mut() {
                    use std::io::Write;
                    let _ = writeln!(f, "{},{},{},{},{:.4},{:.4},{:.4}", frame_idx, pts_ms_now, audio_clock_ms, delta_ms, gpu.last_upload_ms, render_ms, total_ms);
                }
                if let Some(f) = av_log.as_mut() {
                    use std::io::Write;
                    let _ = writeln!(f, "{:.3},{},{},{},{}", t_start.elapsed().as_secs_f64()*1000.0, pts_ms_now, audio_clock_ms, delta_ms, paused);
                }
                frame_idx += 1;
                if frame_times_ms.len() < 600 { frame_times_ms.push(render_ms); }
                frame_count += 1;
                let now = Instant::now();
                if now.duration_since(fps_timer) >= Duration::from_secs(1) {
                    fps = frame_count as f32 / now.duration_since(fps_timer).as_secs_f32();
                    let mut sorted = frame_times_ms.clone();
                    sorted.sort_by(|a,b| a.partial_cmp(b).unwrap());
                    let p50 = sorted.get(sorted.len()/2).copied().unwrap_or(0.0);
                    let p95 = sorted.get((sorted.len()*95/100).min(sorted.len().saturating_sub(1))).copied().unwrap_or(0.0);
                    eprintln!("METRIC fps={:.2} render_p50_ms={:.3} render_p95_ms={:.3} upload_ms={:.3} samples={}", fps, p50, p95, gpu.last_upload_ms, sorted.len());
                    frame_times_ms.clear();
                    frame_count = 0;
                    fps_timer = now;
                    let (vw, vh) = last_frame.as_ref().map(|f| (f.width, f.height)).unwrap_or((dec.info.width, dec.info.height));
                    update_title(&window, paused, left_mode, right_mode, vw, vh, gpu.size.0, gpu.size.1 as u32, fps);
                    *control_state.right_mode_name.lock().unwrap() = right_mode.name().to_string();
                    *control_state.left_mode_name.lock().unwrap() = left_mode.name().to_string();
                }

                let elapsed = last_present.elapsed();
                if elapsed < Duration::from_millis(4) {
                    std::thread::sleep(Duration::from_millis(4) - elapsed);
                }
                last_present = Instant::now();
            }
            Event::WindowEvent { event: WindowEvent::KeyboardInput { event: key, .. }, .. } => {
                if key.state == ElementState::Pressed {
                    if key.physical_key == PhysicalKey::Code(KeyCode::KeyC) {
                        subs_enabled = !subs_enabled;
                        eprintln!("Subtitles: {}", if subs_enabled {"on"} else {"off"});
                    } else {
                        handle_key(key, &mut right_mode, &mut left_mode, &mut paused, &dec, &audio);
                    }
                }
            }
            Event::AboutToWait => { window.request_redraw(); }
            _ => {}
        }
    })?;

    Ok(())
}

fn apply_action(action: Action, paused: &mut bool, left: &mut UpscaleMode, right: &mut UpscaleMode, dec: &decoder::DecoderHandle, audio: &Option<audio_out::AudioOut>) {
    match action {
        Action::PlayPause => {
            if dec.eof.load(Ordering::SeqCst) {
                // restart from beginning
                dec.seek_to_ms.store(0, Ordering::SeqCst);
                dec.eof.store(false, Ordering::SeqCst);
                *paused = false;
                dec.paused.store(false, Ordering::SeqCst);
                if let Some(a) = audio { a.clear(); }
            } else {
                *paused = !*paused;
                dec.paused.store(*paused, Ordering::SeqCst);
                if *paused { if let Some(a) = audio { a.clear(); } }
            }
        }
        Action::Back10 => { seek_rel(dec, audio, -10.0); }
        Action::Fwd10 => { seek_rel(dec, audio, 10.0); }
        Action::PrevMode => { *right = right.prev(); eprintln!("Right upscaler: {}", right.name()); }
        Action::NextMode => { *right = right.next(); eprintln!("Right upscaler: {}", right.name()); }
        Action::CycleLeft => {
            *left = match *left { UpscaleMode::Bilinear => UpscaleMode::Nearest, _ => UpscaleMode::Bilinear };
            eprintln!("Left baseline: {}", left.name());
        }
        Action::None => {}
    }
}

fn seek_rel(dec: &decoder::DecoderHandle, audio: &Option<audio_out::AudioOut>, delta_sec: f64) {
    let cur = dec.current_pts_ms.load(Ordering::SeqCst) as f64 / 1000.0;
    seek_to(dec, audio, ((cur + delta_sec).max(0.0) * 1000.0) as u64);
}

fn seek_to(dec: &decoder::DecoderHandle, audio: &Option<audio_out::AudioOut>, target_ms: u64) {
    dec.seek_to_ms.store(target_ms, Ordering::SeqCst);
    dec.eof.store(false, Ordering::SeqCst);
    if let Some(a) = audio { a.clear(); a.reset_clock(target_ms); }
    eprintln!("Seek -> {:.1}s", target_ms as f64 / 1000.0);
}

fn handle_key(key: KeyEvent, right: &mut UpscaleMode, left: &mut UpscaleMode, paused: &mut bool, dec: &decoder::DecoderHandle, audio: &Option<audio_out::AudioOut>) {
    match key.physical_key {
        PhysicalKey::Code(KeyCode::Escape) | PhysicalKey::Code(KeyCode::KeyQ) => {
            dec.stop.store(true, Ordering::SeqCst);
            std::process::exit(0);
        }
        PhysicalKey::Code(KeyCode::Space) => { apply_action(Action::PlayPause, paused, left, right, dec, audio); }
        PhysicalKey::Code(KeyCode::ArrowRight) => { apply_action(Action::Fwd10, paused, left, right, dec, audio); }
        PhysicalKey::Code(KeyCode::ArrowLeft) => { apply_action(Action::Back10, paused, left, right, dec, audio); }
        PhysicalKey::Code(KeyCode::ArrowUp) | PhysicalKey::Code(KeyCode::Tab) => { apply_action(Action::NextMode, paused, left, right, dec, audio); }
        PhysicalKey::Code(KeyCode::ArrowDown) => { apply_action(Action::PrevMode, paused, left, right, dec, audio); }
        PhysicalKey::Code(KeyCode::KeyL) => { apply_action(Action::CycleLeft, paused, left, right, dec, audio); }
        PhysicalKey::Code(KeyCode::KeyC) => { /* toggled in main via special case */ }
        PhysicalKey::Code(KeyCode::Digit1) => { *right = UpscaleMode::Nearest; }
        PhysicalKey::Code(KeyCode::Digit2) => { *right = UpscaleMode::Bilinear; }
        PhysicalKey::Code(KeyCode::Digit3) => { *right = UpscaleMode::BicubicCatmullRom; }
        PhysicalKey::Code(KeyCode::Digit4) => { *right = UpscaleMode::Lanczos2; }
        PhysicalKey::Code(KeyCode::Digit5) => { *right = UpscaleMode::Fsr1; }
        PhysicalKey::Code(KeyCode::Digit6) => { *right = UpscaleMode::BicubicMitchell; }
        PhysicalKey::Code(KeyCode::Digit7) => { *right = UpscaleMode::Lanczos3; }
        PhysicalKey::Code(KeyCode::Digit8) => { *right = UpscaleMode::Hermite; }
        PhysicalKey::Code(KeyCode::Digit9) => { *right = UpscaleMode::Spline16; }
        PhysicalKey::Code(KeyCode::Digit0) => { *right = UpscaleMode::BilinearSharpen; }
        _ => {}
    }
}

fn resample_to_device(chunk: &decoder::AudioChunk, dev_channels: u16, dev_rate: u32) -> Vec<f32> {
    let mut samples = chunk.samples.clone();
    if chunk.channels != dev_channels { samples = convert_channels(&samples, chunk.channels, dev_channels); }
    if chunk.sample_rate != dev_rate && chunk.sample_rate > 0 && dev_rate > 0 {
        samples = resample_linear(&samples, dev_channels, chunk.sample_rate, dev_rate);
    }
    samples
}

fn convert_channels(input: &[f32], in_ch: u16, out_ch: u16) -> Vec<f32> {
    if in_ch == out_ch { return input.to_vec(); }
    let frames = input.len() / in_ch.max(1) as usize;
    let mut out = Vec::with_capacity(frames * out_ch as usize);
    for i in 0..frames {
        let base = i * in_ch as usize;
        if in_ch == 1 && out_ch == 2 {
            let v = input.get(base).copied().unwrap_or(0.0);
            out.push(v); out.push(v);
        } else if in_ch == 2 && out_ch == 1 {
            let l = input.get(base).copied().unwrap_or(0.0);
            let r = input.get(base+1).copied().unwrap_or(0.0);
            out.push((l + r) * 0.5);
        } else {
            for c in 0..out_ch as usize {
                let v = if c < in_ch as usize { input.get(base + c).copied().unwrap_or(0.0) } else { 0.0 };
                out.push(v);
            }
        }
    }
    out
}

fn resample_linear(input: &[f32], channels: u16, in_rate: u32, out_rate: u32) -> Vec<f32> {
    if in_rate == out_rate { return input.to_vec(); }
    let ch = channels.max(1) as usize;
    let in_frames = input.len() / ch;
    if in_frames == 0 { return Vec::new(); }
    let out_frames = ((in_frames as u64 * out_rate as u64) / in_rate as u64) as usize;
    let mut out = Vec::with_capacity(out_frames * ch);
    for of in 0..out_frames {
        let src_pos = (of as f64 * in_rate as f64) / out_rate as f64;
        let i0 = src_pos.floor() as usize;
        let i1 = (i0 + 1).min(in_frames - 1);
        let t = (src_pos - i0 as f64) as f32;
        for c in 0..ch {
            let s0 = input.get(i0 * ch + c).copied().unwrap_or(0.0);
            let s1 = input.get(i1 * ch + c).copied().unwrap_or(0.0);
            out.push(s0 + (s1 - s0) * t);
        }
    }
    out
}












