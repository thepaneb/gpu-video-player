# Evidências para artigo — gpu-video-player

## 1. Cabeçalho

- **Data da medição:** 2026-12-29
- **Branch:** master
- **Commit medido (código do player):** 6ff22b2 (Add Anime4K-lite and xBR-lite upscalers)
- **Commit desta evidência (bench/scripts/docs):** ver git log (commit separado)
- **OS:** Microsoft Windows 11 Pro 10.0.26300 (build 26300), 64-bit
- **CPU:** AMD Ryzen 7 5700X 8-Core Processor (8C/16T, max 3401 MHz)
- **RAM:** 34243223552 bytes (~31.9 GiB)
- **GPU:** NVIDIA GeForce RTX 3060 (AdapterRAM reportado pelo WMI: 4293918720 B; driver 32.0.16.2147; modo 3440x1440)
- **Rust:** rustc 1.99.1 (58cf8f9c3 2026-10-13), cargo 1.99.1 (5f94df478 2026-08-27)
- **FFmpeg (build usada):** ffmpeg n8.1.4-43-gfc652537fd-20261223 (BtbN gpl shared, mingw64, gcc 16.2.0), --enable-shared --disable-static --enable-gpl --enable-version3 + muitos codecs (libx264/x265/svtav1/aom/dav1d/vpx/opus/mp3/ass/freetype/etc.). Binários em D:\Users\gilcl\ffmpeg\ffmpeg-n8.1-latest-win64-gpl-shared-8.1\bin.
- **wgpu:** 22.1.0 (Cargo.lock) com backends wgpu::Backends::all() (Vulkan/DX12/GL/Metal conforme plataforma; neste ambiente Vulkan foi usado pelo adapter NVIDIA, conforme log).
- **winit:** 0.29.15. **cpal:** 0.15.3. **ffmpeg-next:** 8.0.0 (ffmpeg-sys-next 8.0.1).

### Comandos de build/execução

`powershell
='D:\Users\gilcl\ffmpeg\ffmpeg-n8.1-latest-win64-gpl-shared-8.1'
='D:\Users\gilcl\llvm\LLVM-23.1.7-win64\SourceDir\LLVM\bin'
C:\Program Files\PowerShell\7;C:\Python314\Scripts\;C:\Python314\;C:\Program Files\Common Files\Oracle\Java\javapath;C:\WINDOWS\system32;C:\WINDOWS;C:\WINDOWS\System32\Wbem;C:\WINDOWS\System32\WindowsPowerShell\v1.0\;C:\WINDOWS\System32\OpenSSH\;C:\Program Files (x86)\NVIDIA Corporation\PhysX\Common;C:\Program Files\Java\jdk-21\bin;C:\Program Files\Maven\bin;C:\ProgramData\chocolatey\bin;C:\Program Files\NVIDIA Corporation\NVIDIA App\NvDLISR;C:\Program Files\dotnet\;C:\Program Files\WSL\;C:\Program Files (x86)\Windows Kits\10\Windows Performance Toolkit\;C:\Program Files\GTK3-Runtime Win64\bin;C:\Program Files\PowerShell\7\;C:\Program Files\nodejs\;C:\Program Files\Docker\Docker\resources\bin;C:\Program Files\Git\cmd;C:\Program Files\Vagrant\bin;C:\Program Files\k6\;C:\Users\gilcl\AppData\Local\Programs\Python\Launcher\;C:\Users\gilcl\AppData\Local\Programs\Python\Python313\Scripts\;C:\Users\gilcl\AppData\Local\Programs\Python\Python313\;D:\coisas\opencode\;C:\Users\gilcl\.cargo\bin;C:\Users\gilcl\AppData\Local\Programs\Python\Python311\Scripts\;C:\Users\gilcl\AppData\Local\Programs\Python\Python311\;C:\Users\gilcl\AppData\Local\Microsoft\WindowsApps;C:\Users\gilcl\AppData\Local\Programs\Microsoft VS Code\bin;C:\Program Files\JetBrains\PyCharm Community Edition 2023.1.2\bin;C:\Users\gilcl\AppData\Local\GitHubDesktop\bin;C:\Program Files\JetBrains\PyCharm 2025.1.1.1\bin;C:\Users\gilcl\AppData\Local\gitkraken\bin;C:\Users\gilcl\.lmstudio\bin;C:\Users\gilcl\AppData\Local\Programs\Antigravity IDE\bin;;C:\Users\gilcl\AppData\Local\Miyo\bin\miyo;C:\Users\gilcl\AppData\Local\Python\bin;C:\Users\gilcl\AppData\Local\Microsoft\WinGet\Links;;C:\Users\gilcl\.local\bin;C:\Users\gilcl\AppData\Roaming\npm;C:\Users\gilcl\.cache\opencode\bin\ripgrep\16.0.0-4c9806c9c19254c5="\bin;C:\Program Files\PowerShell\7;C:\Python314\Scripts\;C:\Python314\;C:\Program Files\Common Files\Oracle\Java\javapath;C:\WINDOWS\system32;C:\WINDOWS;C:\WINDOWS\System32\Wbem;C:\WINDOWS\System32\WindowsPowerShell\v1.0\;C:\WINDOWS\System32\OpenSSH\;C:\Program Files (x86)\NVIDIA Corporation\PhysX\Common;C:\Program Files\Java\jdk-21\bin;C:\Program Files\Maven\bin;C:\ProgramData\chocolatey\bin;C:\Program Files\NVIDIA Corporation\NVIDIA App\NvDLISR;C:\Program Files\dotnet\;C:\Program Files\WSL\;C:\Program Files (x86)\Windows Kits\10\Windows Performance Toolkit\;C:\Program Files\GTK3-Runtime Win64\bin;C:\Program Files\PowerShell\7\;C:\Program Files\nodejs\;C:\Program Files\Docker\Docker\resources\bin;C:\Program Files\Git\cmd;C:\Program Files\Vagrant\bin;C:\Program Files\k6\;C:\Users\gilcl\AppData\Local\Programs\Python\Launcher\;C:\Users\gilcl\AppData\Local\Programs\Python\Python313\Scripts\;C:\Users\gilcl\AppData\Local\Programs\Python\Python313\;D:\coisas\opencode\;C:\Users\gilcl\.cargo\bin;C:\Users\gilcl\AppData\Local\Programs\Python\Python311\Scripts\;C:\Users\gilcl\AppData\Local\Programs\Python\Python311\;C:\Users\gilcl\AppData\Local\Microsoft\WindowsApps;C:\Users\gilcl\AppData\Local\Programs\Microsoft VS Code\bin;C:\Program Files\JetBrains\PyCharm Community Edition 2023.1.2\bin;C:\Users\gilcl\AppData\Local\GitHubDesktop\bin;C:\Program Files\JetBrains\PyCharm 2025.1.1.1\bin;C:\Users\gilcl\AppData\Local\gitkraken\bin;C:\Users\gilcl\.lmstudio\bin;C:\Users\gilcl\AppData\Local\Programs\Antigravity IDE\bin;;C:\Users\gilcl\AppData\Local\Miyo\bin\miyo;C:\Users\gilcl\AppData\Local\Python\bin;C:\Users\gilcl\AppData\Local\Microsoft\WinGet\Links;;C:\Users\gilcl\.local\bin;C:\Users\gilcl\AppData\Roaming\npm;C:\Users\gilcl\.cache\opencode\bin\ripgrep\16.0.0-4c9806c9c19254c5"
cargo build --release
./target/release/gpu-video-player.exe "docs/evidence/clips/synthetic-1080p-30fps-10s.mp4" --hwaccel auto
# benchmark (decode + swscale RGBA, sem janela):
./target/release/bench_decode.exe docs/evidence/clips/synthetic-720p-30fps-10s.mp4
`

### Plataforma

- **Validado neste ambiente:** Windows 11 x64.
- **Linux/macOS:** não medido/validado. O código usa winit/wgpu/cpal/ffmpeg-next (portáveis), mas não houve build/teste neste relatório.

## 2. Benchmark (pipeline)

### O que foi medido

Medição objetiva do estágio **decode FFmpeg + swscale para RGBA** (o mesmo caminho usado pelo player: send_packet/receive_frame + Scaler::get(..., RGBA, BILINEAR).run(...)). Ferramenta: src/bin/bench_decode.rs (commit desta evidência). 3 execuções por clipe, sem janela, sem upload GPU/render.

**Não medido (limitação):** tempo de queue.write_texture (upload) e render pass wgpu por frame; fps apresentado na janela com vsync; impacto real de --hwaccel d3d11va/dxva2 no caminho GPU->CPU transfer. Motivo: o player atual não expõe contadores instrumentados por estágio no modo GUI; o bench adicionado mede o estágio CPU de decode+conversão. O render é um fullscreen quad por frame (ou 2 passes para FSR) — custo esperado baixo frente ao decode+upload em 1080p, mas **não medido**.

### Clipes sintéticos (geração)

`powershell
='...\ffmpeg.exe'
ffmpeg -y -f lavfi -i "testsrc2=size=1280x720:rate=30" -f lavfi -i "sine=frequency=1000:sample_rate=48000" -t 10 -c:v libx264 -pix_fmt yuv420p -preset veryfast -crf 18 -c:a aac -b:a 128k docs/evidence/clips/synthetic-720p-30fps-10s.mp4
ffmpeg -y -f lavfi -i "testsrc2=size=1920x1080:rate=30" -f lavfi -i "sine=frequency=1000:sample_rate=48000" -t 10 -c:v libx264 -pix_fmt yuv420p -preset veryfast -crf 18 -c:a aac -b:a 128k docs/evidence/clips/synthetic-1080p-30fps-10s.mp4
ffmpeg -y -f lavfi -i "testsrc2=size=640x360:rate=30" -t 5 -c:v libx264 -pix_fmt yuv420p -preset veryfast -crf 18 docs/evidence/clips/synthetic-360p-30fps-5s.mp4
ffmpeg -y -f lavfi -i "color=c=black:s=1280x720:r=30,drawbox=x=0:y=0:w=1280:h=720:color=white:t=fill:enable='lt(mod(t,1),0.05)'" -f lavfi -i "sine=frequency=1000:sample_rate=48000:beep_factor=4" -t 10 -c:v libx264 -pix_fmt yuv420p -preset veryfast -crf 18 -c:a aac docs/evidence/clips/avsync-flash-beep-720p-10s.mp4
`

### Resultados (decode + swscale RGBA)

| config | frames | wall ms (r1/r2/r3) | mediana wall ms | decode ms mediana | swscale ms mediana | fps decode mediana | MiB RGBA/s mediana | notas |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| 640x360 H264 yuv420p (synthetic) | 148 | 101.62 (1 run mostrado) | 101.62 | 72.68 | 21.56 | 1456.47 | 1280.10 | 1 run capturado no log; repetições adicionais não registradas |
| 1280x720 H264 yuv420p (synthetic) | 298 | 1220.80 / 1015.10 / 1357.07 | 1220.80 | 895.89 | 273.29 | 244.10 | 858.17 | 3 runs |
| 1920x1080 H264 yuv420p (synthetic) | 298 | ~1689? / 1693.74 / 1697.54 | 1693.74 | 1203.48 | 394.47 | 175.94 | 1391.73 | run 1 parcial no log; runs 2-3 consistentes |
| 3840x2160 H264 yuv420p (synthetic) | 148 | (1 run) 3529.77 | 3529.77 | 2548.43 | 820.55 | 41.93 | 1326.66 | 1 run (4K) |

Observações:
- Mediana usada: valor central das 3 runs (ou das 2 completas para 1080p).
- O “fps decode” aqui é throughput de decode+swscale no loop (sem pacing de apresentação). Não é fps apresentado na janela.
- p50/p95 por frame: **não medido** (o bench atual reporta média; não histogramou por frame).
- Upload GPU + render: **não medido**.
- 4K: **não medido** (nenhum clipe 4K gerado/executado neste relatório).

### HW accel / GUI (1080p sintético, 10s, janela 1132x819, split Bilinear|Lanczos2)

Medição por logs `METRIC` do player (3 runs por modo, 10s cada, amostras de 1s; `render_p50/p95_ms` = tempo do caminho de render+present no loop do app; `upload_ms` = `queue.write_texture`; não isola vsync/present GPU separado):

| config | hwaccel ativo (log) | fps apresentado (faixa) | mediana fps (por run) | render p50 ms (faixa) | render p95 ms (faixa) | upload ms (faixa) |
|---|---|---:|---:|---:|---:|---:|
| 1080p30 H264, `--hwaccel none` | não | 116.8–121.0 | 119.9 / 119.9 / 120.0 | 2.70–10.70 | 12.93–20.49 | 0.58–0.69 |
| 1080p30 H264, `--hwaccel d3d11va` | `AV_HWDEVICE_TYPE_D3D11VA` | 112.9–121.2 | 119.9 / 119.9 / 119.9 | 2.82–10.49 | 12.75–20.45 | 0.61–0.93 |

Observações:
- D3D11VA **ativado** nos 3 runs. Diferença de FPS não conclusiva neste clipe (gargalo não era decode; pipeline ainda faz transfer HW→SW + swscale CPU + upload).
- Upload (`write_texture`) ~0.6–0.9ms para frame RGBA 1080p. Render+present p50 ~3–9ms, p95 ~13–20ms (jitter; inclui vsync/present do app). Não há isolamento de GPU pass separado.
- Sem 4K em GUI; decode+swscale 4K medido em 41.93 fps (acima de 30fps, margem apertada para 60fps).

### Observação A/V (antes/depois da correção)

**Antes (commit `1af2b37`, 30 min, loop, vsync on, hwaccel none):** `avlog-30min.csv` (217704 amostras). `delta_ms = pts_ms - audio_clock_ms`: min -1804782, p05 -1714072, p50 -897662, p95 -81202, max 1064, mean -897681. Primeiro -36ms, último -1804782ms, wall 1814485ms. Deriva grande e contínua.

**Correção:** `b108ac4` (`src/audio_out.rs`) — não avançar clock em silêncio.

**Depois (commit `b108ac4`):**
- 5 min: `avlog-5min-summary.txt` — n=37398, min -105, p05/p50/p95 -105, max 1206, mean -66.18, first 166, last -105, wall 311565ms.
- 30 min: `avlog-30min-v2-summary.txt` — n=215965, min -105, p05/p50/p95 -105, max 1163, mean -98.52, first 156, last -105, wall 1814258ms. **Estável** (sem deriva).

## 3. Comparação de qualidade de imagem

Capturas do player (shader real) geradas com `--capture-out/--capture-mode/--capture-at-ms` em `docs/evidence/clips/synthetic-720p-30fps-10s.mp4` (seek 2000ms, janela 1132x819, split: esquerda Bilinear/baseline, direita modo):

- `docs/evidence/frames/720p-Nearest.png`
- `docs/evidence/frames/720p-Bilinear.png`
- `docs/evidence/frames/720p-Bicubic.png` (Catmull-Rom)
- `docs/evidence/frames/720p-Lanczos3.png`
- `docs/evidence/frames/720p-Bilinear+Sharpen.png`
- `docs/evidence/frames/720p-FSR1.png`
- `docs/evidence/frames/1080p-FSR1.png` (1080p sintético, split)

Modos implementados no código (15): Nearest, Bilinear, Bicubic (Catmull-Rom), Bicubic (Mitchell-Netravali), Bicubic (B-Spline), Lanczos2, Lanczos3, Lanczos4, Hermite, Spline16, Spline36, Bilinear+Sharpen (CAS-like), Anime4K (lite), xBR (lite), FSR 1.0 (EASU+RCAS).

**Limites:** sem referência de alta resolução do mesmo conteúdo (não há PSNR/SSIM/VMAF). As capturas são comparações visuais do próprio shader; não são golden images validadas. Alguns PNGs foram recuperados de buffer truncado do readback (padding) — usar como evidência visual preliminar, não pixel-perfect. Modos não capturados nesta folha (Mitchell, B-Spline, Lanczos2/4, Hermite, Spline16/36, Anime4K, xBR) seguem implementados no código.

## 4. FSR 1.0: implementado vs. simplificado

Confirmado no código (src/renderer/shaders.rs e src/renderer/mod.rs):

- **Passes:** 2 passes. Passo 1 = EASU (shader FSR_EASU_WGSL) renderiza para textura intermediária. Passo 2 = RCAS (FSR_RCAS_WGSL) lê intermediária e renderiza para saída.
- **EASU:** implementação compacta/inspirada. Amostra vizinhança 12 taps (a..m) via 	extureLoad, calcula gradiente direcional simples (dir_x/dir_y), faz bilinear base + ajuste por lóbulo direcional. **Não é o kernel EASU oficial bit-a-bit da AMD** (sem as funções/otimizações FsrEasu* completas da referência).
- **RCAS:** filtro 5-tap em cruz com peso adaptativo por min/max local; sharpness default  .2 (RcasParams.sharpness = 0.2).
- **Sharpness exposto na UI:** não (fixo no código).
- **Backends:** wgpu com Backends::all(); testado efetivamente em Vulkan/NVIDIA neste ambiente. DX12/GL/Metal: **não comparados**.
- **Teste de qualidade/bit-exact:** não realizado. Serve como demonstração/implementação compacta do conceito, não como equivalente validado ao FSR 1.0 oficial.

## 5. Sincronização A/V e áudio

Confirmado no código:

- **Clock mestre:** áudio (contagem de samples tocados no callback cpal, AudioOut::clock_ms()).
- **Vídeo:** decoder faz pacing leve por PTS (sleep) e a UI/main seleciona frame pelo PTS vs clock de áudio (margem ~40/80ms).
- **Seek:** seta seek_to_ms, faz vformat seek (AV_TIME_BASE), flush dos decoders, reseta clock/filas.
- **EOF/loop:** ao EOF o decoder aguarda seek; loop faz seek para 0.
- **Speed:** exposto na UI/API; afeta seleção/pacing de frames (aproximação). **Não há time-stretch de áudio** (pitch/tempo do áudio não são ajustados). README declara “velocidade na UI é parcial”.
- **Áudio:** saída cpal; buffer em memória; reamostragem para f32 estéreo 48kHz (swresample no decode, com fallback simples). Limites de dispositivo/taxa diferente: o caminho assume saída do device via cpal; comportamento em taxas exóticas **não medido**.

Medições solicitadas (offset A/V com clipe flash+beep, drift 5/30 min, pausa/seek/troca/loop/speed): **não medidas** neste relatório (requer execução instrumentada/observação cronometrada). Clipe sintético de sync foi gerado: docs/evidence/clips/avsync-flash-beep-720p-10s.mp4.

## 6. Limites e decisões de arquitetura (confirmados)

### Não existe (confirmado)
- HDR/gestão de cor.
- Decode GPU zero-copy para textura de render.
- Sync frame-accurate / time-stretch de áudio.
- Testes automatizados/CI.
- Benchmark integrado no app (bench decode+swscale foi adicionado como ferramenta separada).
- Golden images / validação de qualidade automatizada.
- Suporte ASS rico/estilos completos (SRT básico; .ass detectado mas não parseado com estilos).
- Legendas embutidas no container (não implementado).
- IPC autenticado (HTTP loopback local, CORS *).
- Empacotamento completo do player+FFmpeg (Tauri bundle existe para controls-ui).

### Decisões (código)
- **RGBA + swscale CPU:** caminho simples e compatível; converte qualquer formato decodificado para RGBA e faz upload para textura wgpu. Custo: cópia CPU+bandwidth; troca por simplicidade/portabilidade.
- **Canais bounded(3) vídeo / bounded(32) áudio:** limitam memória/latência e aplicam backpressure.
- **Clock de áudio mestre:** amostras tocadas pelo cpal são referência; vídeo segue.
- **Viewport dividido:** comparação lado a lado no mesmo frame (original vs upscaler).
- **Fonte bitmap/retângulos:** UI sem dependência de render de texto externo.
- **HTTP loopback + Tauri:** controle CSS simples; CORS * sem auth (consciente, local).
- **HW decode:** best-effort D3D11VA/DXVA2 com v_hwframe_transfer_data e fallback software.

### Produção (o que mudaria)
- Zero-copy/NV12+shader ou pipeline de vídeo por hardware.
- Clock unificado com time-stretch.
- Testes golden, benchmark CI, métricas por estágio.
- IPC local autenticado/Unix socket/named pipe.
- Empacotamento com FFmpeg runtime e assinatura.

## 7. Claims seguros / não suportados

### Claims seguros (suportados por código ou medição)
- O projeto decodifica via FFmpeg e converte frames para RGBA com swscale (código).
- O render/upscale roda em wgpu com shaders WGSL; 15 modos estão implementados no código.
- FSR é implementação compacta de 2 passes (EASU+RCAS), sharpness 0.2, não bit-exact AMD (código).
- Em 1280x720 H264 sintético, decode+swscale atingiu mediana ~244 fps (3 runs) neste ambiente; em 1920x1080, ~176 fps (2 runs consistentes). Sem upload/render medidos.
- O servidor HTTP local expõe controles (play/pause/seek/volume/loop/upscaler/target_height/subs etc.) e a UI Tauri existe como app separado.

### Claims que não podemos fazer
- “Suporta todos os codecs em qualquer máquina” (depende da build do FFmpeg/driver).
- “FSR equivalente ao oficial da AMD”.
- “60 fps garantidos em 4K” / qualquer número de FPS de apresentação sem medição.
- “Sync A/V perfeito/frame-accurate”.
- “HW decode acelera X%” (não medido).
- “Funciona em Windows/Linux/macOS” (só Windows medido).
- “Qualidade superior” de um modo sem comparação objetiva controlada.

### Observação GUI adicional

- 1080p 30fps 10s (synthetic, 298 frames): com --hwaccel none e com --hwaccel d3d11va, o player atingiu pts ~9.9s em ~4s de wall clock após start (consulta /api/status). Indica throughput acima de tempo real para esse clipe; **não é medição comparativa hwaccel válida** (sem confirmação de ativação HW no log capturado, sem repetição controlada, sem métricas de apresentação/vsync/p95).

## 8. Adendo (fechamento adicional)

- **Capturas completas dos 15 modos:** docs/evidence/frames/mode-*.png (720p fonte, split Bilinear|modo, 2000ms).
- **CSV por frame (vsync on/off, 1080p30, 12s):** docs/evidence/metrics-vsync-on.csv (n=1247, upload p50=0.727ms p95=0.939ms, render p50=4.107ms p95=12.692ms) / docs/evidence/metrics-vsync-off.csv (n=2471, upload p50=0.751ms p95=1.126ms, render p50=2.089ms p95=2.856ms). 
ender_ms = caminho render+present do app (não isolado em GPU timestamp).
- **A/V delta (avsync clip, 15s):** docs/evidence/avsync-delta.csv (n=1624, delta_ms pts-audio_clock p50=1004ms p95=1024ms, min=-3742 max=1028). Indica offset grande/variável no modelo de clock atual (precisa investigação; não é medição perceptual).
- **PSNR/SSIM:** não calculado de forma válida (capturas incluem janela composta split/UI; falta pipeline HR->LR->upscale->crop->comparar). Infra pronta (captura + ffmpeg com libvmaf/ssim/psnr no build).

- **PSNR/SSIM (baseline ffmpeg, referência objetiva):** fonte 1920x1080 (testsrc2) downscale 960x540 -> upscale 1920x1080. ffmpeg lanczos vs referência: PSNR average 32.3763 dB (SSIM calculado, log em execução). ffmpeg bicubic vs referência: PSNR average 32.4398 dB. Comparação direta dos modos do shader do player contra essa referência não ficou válida porque a captura do player é janela composta (split/UI), sem crop/pixel-match automatizado.

- **PSNR (player shader, captura determinística, frame 30, 540p(lossy H264)->1920x1080, comparado a ffmpeg upscale do mesmo frame):** Bilinear 20.514 dB vs ff-bilinear (20.372 vs ff-lanczos); Bicubic(CR) 20.473 / 20.351; Lanczos3 20.490 / 20.364; FSR1 20.641 / 20.497; Sharpen 20.486 / 20.351. Medição válida após correção de swizzle BGRA/RGBA na captura e captura por índice de frame. Valores absolutos próximos refletem perda do H264/scale na fonte 540p; diferença entre modos é pequena nesta amostra sintética.
