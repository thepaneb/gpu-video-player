# gpu-video-player

Player de vídeo/áudio em Rust com **FFmpeg** (decodificação) e **wgpu** (renderização/upscaling em GPU), com controles em janela nativa e UI web/Tauri.

## Recursos

- **Decoders A/V (FFmpeg)**: usa os decoders disponíveis na build do FFmpeg instalada (H.264/H.265/AV1/VP9/MPEG-2/AAC/MP3/Opus/FLAC etc.).
- **HW decode (best-effort)**: `--hwaccel auto|none|d3d11va|dxva2` (D3D11VA/DXVA2 com `hwframe_transfer_data` + fallback para software).
- **Upscaling em GPU (WGSL/wgpu, 15 modos)**: Nearest, Bilinear, Bicubic (Catmull-Rom), Bicubic (Mitchell-Netravali), Bicubic (B-Spline), Lanczos2, Lanczos3, Lanczos4, Hermite, Spline16, Spline36, Bilinear+Sharpen (CAS), Anime4K (lite), xBR (lite), FSR 1.0 (EASU+RCAS).
- **Comparação lado a lado**: original (Nearest) à esquerda vs upscaler selecionado à direita.
- **Controles**: play/pause, seek, stop, volume/mute, loop, fullscreen, velocidade (UI/estado), playlist/pasta, próximo/anterior, abrir arquivo, arrastar-e-soltar.
- **Legendas**: `.srt` (auto ao lado do vídeo), toggle (`C` / API / botão).
- **UI**: barra na própria janela + página de controle CSS em `http://127.0.0.1:8765/` + app Tauri em `controls-ui/`.
- **Evidência/bench**: `src/bin/bench_decode.rs`, captura determinística (`--capture-out`, `--capture-mode`, `--capture-frame`, `--capture-single`, `--capture-width/--capture-height`), métricas CSV (`--metrics-csv`), log A/V (`--av-log`), clipes/frames em `docs/evidence/` e relatório em `docs/article-evidence.md`.

## Pré-requisitos (Windows)

- Rust (stable)
- FFmpeg shared + dev (headers/libs) acessível por `FFMPEG_DIR` (ou pkg-config)
- Para compilar o `ffmpeg-sys-next`: LLVM/libclang (`LIBCLANG_PATH`)

Exemplo (PowerShell):
```powershell
$env:FFMPEG_DIR="D:\caminho\ffmpeg-shared"
$env:LIBCLANG_PATH="C:\caminho\LLVM\bin"
$env:PATH="$env:FFMPEG_DIR\bin;$env:PATH"
```

## Build e execução

```powershell
cargo build --release
.\target\release\gpu-video-player.exe "C:\caminho\video.mp4" --hwaccel auto
```

Controles de teclado: `Space` play/pause, `←/→` seek, `↑/↓` upscaler, `1-0` modos, `L` original, `C` legendas, `Q/Esc` sair.

## UI Tauri (controles)

```powershell
cd controls-ui
npm install
npx tauri dev
# ou build:
npx tauri build
```

A UI consome a API local do player (`http://127.0.0.1:8765`).

## Estrutura

- `src/decoder/` — demux/decode FFmpeg, swscale RGBA, swresample áudio, hwaccel best-effort.
- `src/renderer/` — wgpu + shaders WGSL (upscale/FSR).
- `src/audio_out.rs` — saída de áudio (cpal).
- `src/control_server.rs` — API/controle HTTP local.
- `src/subtitle.rs` — legendas SRT.
- `controls-ui/` — controles em Tauri (HTML/CSS/JS).

## Notas / limitações

- FSR1 é uma implementação compacta (EASU+RCAS) em WGSL (12 taps EASU + RCAS 5 taps, sharpness 0.2), **não** bit-exact AMD.
- HW decode é best-effort com fallback para software.
- Velocidade na UI é parcial (pacing de vídeo; sem time-stretch de áudio).
- **A/V sync:** run de 30 min no commit `1af2b37` mostrou deriva grande (delta pts-audio_clock chegou a -1,804,782ms). Correção (`b108ac4`, não avançar clock em silêncio) validada em 5 min (delta p50/p95 -105ms) e **30 min pós-correção** (`avlog-30min-v2-summary.txt`: n=215965, p05/p50/p95=-105ms, min -105, max 1163, mean -98.52, first 156, last -105, wall 1814258ms) — estável.
