use anyhow::{Context, Result, anyhow};
use crossbeam_channel::{Sender, bounded};
use ff::format::Pixel;
use ff::media::Type;
use ff::software::scaling::{context::Context as Scaler, flag::Flags};
use ff::util::frame::video::Video;
use ffmpeg_next as ff;
use ffmpeg_next::ffi;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct VideoFrame {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub pts_sec: f64,
}

#[derive(Clone)]
pub struct AudioChunk {
    pub samples: Vec<f32>, // interleaved
    pub channels: u16,
    pub sample_rate: u32,
    pub pts_sec: f64,
}

pub struct MediaInfo {
    pub width: u32,
    pub height: u32,
    pub duration_sec: Option<f64>,
    pub has_audio: bool,
    pub video_codec: String,
    pub audio_codec: String,
}

pub struct DecoderHandle {
    pub video_rx: crossbeam_channel::Receiver<VideoFrame>,
    pub audio_rx: crossbeam_channel::Receiver<AudioChunk>,
    pub info: MediaInfo,
    pub paused: Arc<AtomicBool>,
    pub seek_to_ms: Arc<AtomicU64>, // u64::MAX = no seek
    pub current_pts_ms: Arc<AtomicU64>,
    pub stop: Arc<AtomicBool>,
    pub eof: Arc<AtomicBool>,
    pub speed_bits: Arc<std::sync::atomic::AtomicU32>,
}

pub fn start(path: &Path, hwaccel: &str) -> Result<DecoderHandle> {
    ff::init()
        .context("ffmpeg init (ensure FFmpeg shared libraries are installed and discoverable)")?;

    let input =
        ff::format::input(path).with_context(|| format!("open input {}", path.display()))?;

    let duration_sec = {
        let d = input.duration();
        if d > 0 {
            Some(d as f64 / 1_000_000_f64)
        } else {
            None
        }
    };

    let video_stream = input.streams().best(Type::Video);
    let audio_stream = input.streams().best(Type::Audio);

    let video_index = video_stream.as_ref().map(|s| s.index());
    let audio_index = audio_stream.as_ref().map(|s| s.index());

    let (v_tx, v_rx) = bounded::<VideoFrame>(3);
    let (a_tx, a_rx) = bounded::<AudioChunk>(32);

    let mut video_decoder_info = ("none".to_string(), 0u32, 0u32);
    let mut audio_decoder_info = ("none".to_string(), false);

    if let Some(ref s) = video_stream {
        let ctx = ff::codec::context::Context::from_parameters(s.parameters())?;
        let dec = ctx.decoder().video()?;
        video_decoder_info = (
            dec.codec()
                .map(|c| c.name().to_string())
                .unwrap_or_else(|| "unknown".into()),
            dec.width(),
            dec.height(),
        );
    }
    if let Some(ref s) = audio_stream {
        let ctx = ff::codec::context::Context::from_parameters(s.parameters())?;
        let dec = ctx.decoder().audio()?;
        audio_decoder_info = (
            dec.codec()
                .map(|c| c.name().to_string())
                .unwrap_or_else(|| "unknown".into()),
            true,
        );
    }

    let info = MediaInfo {
        width: video_decoder_info.1,
        height: video_decoder_info.2,
        duration_sec,
        has_audio: audio_decoder_info.1,
        video_codec: video_decoder_info.0,
        audio_codec: audio_decoder_info.0,
    };

    let paused = Arc::new(AtomicBool::new(false));
    let seek_to_ms = Arc::new(AtomicU64::new(u64::MAX));
    let current_pts_ms = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let eof = Arc::new(AtomicBool::new(false));
    let speed_bits = Arc::new(std::sync::atomic::AtomicU32::new(1.0f32.to_bits()));

    let paused_t = paused.clone();
    let seek_t = seek_to_ms.clone();
    let pts_t = current_pts_ms.clone();
    let stop_t = stop.clone();
    let eof_t = eof.clone();
    let path_owned = path.to_path_buf();
    let hwaccel_t = hwaccel.to_string();

    thread::Builder::new()
        .name("decoder".into())
        .spawn(move || {
            if let Err(e) = decode_loop(
                path_owned,
                video_index,
                audio_index,
                v_tx,
                a_tx,
                paused_t,
                seek_t,
                pts_t,
                stop_t,
                eof_t.clone(),
                hwaccel_t,
            ) {
                log::error!("decoder error: {e:#}");
                eof_t.store(true, Ordering::SeqCst);
            }
        })?;

    Ok(DecoderHandle {
        video_rx: v_rx,
        audio_rx: a_rx,
        info,
        paused,
        seek_to_ms,
        current_pts_ms,
        stop,
        eof,
        speed_bits,
    })
}

fn decode_loop(
    path: std::path::PathBuf,
    video_index: Option<usize>,
    audio_index: Option<usize>,
    v_tx: Sender<VideoFrame>,
    a_tx: Sender<AudioChunk>,
    paused: Arc<AtomicBool>,
    seek_to_ms: Arc<AtomicU64>,
    current_pts_ms: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    eof: Arc<AtomicBool>,
    hwaccel: String,
) -> Result<()> {
    let mut ictx = ff::format::input(&path)?;

    let mut hw_pix_fmt: ffi::AVPixelFormat = ffi::AVPixelFormat::AV_PIX_FMT_NONE;
    let mut vdec = if let Some(vi) = video_index {
        let stream = ictx.stream(vi).ok_or_else(|| anyhow!("video stream missing"))?;
        let mut ctx = ff::codec::context::Context::from_parameters(stream.parameters())?;
        let mut hw_device: *mut ffi::AVBufferRef = std::ptr::null_mut();
        if hwaccel != "none" {
            unsafe {
                let mut chosen = ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_NONE;
                if hwaccel == "auto" || hwaccel == "d3d11va" {
                    let t = ffi::av_hwdevice_find_type_by_name(b"d3d11va\0".as_ptr() as *const std::ffi::c_char);
                    if t != ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_NONE { chosen = ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA; hw_pix_fmt = ffi::AVPixelFormat::AV_PIX_FMT_D3D11; }
                }
                if chosen == ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_NONE && (hwaccel == "auto" || hwaccel == "dxva2") {
                    let t = ffi::av_hwdevice_find_type_by_name(b"dxva2\0".as_ptr() as *const std::ffi::c_char);
                    if t != ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_NONE { chosen = ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_DXVA2; hw_pix_fmt = ffi::AVPixelFormat::AV_PIX_FMT_DXVA2_VLD; }
                }
                if chosen != ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_NONE {
                    let ret = ffi::av_hwdevice_ctx_create(&mut hw_device, chosen, std::ptr::null(), std::ptr::null_mut(), 0);
                    if ret >= 0 && !hw_device.is_null() {
                        (*ctx.as_mut_ptr()).hw_device_ctx = ffi::av_buffer_ref(hw_device);
                        eprintln!("HW decode enabled: {:?}", chosen);
                    } else {
                        eprintln!("HW decode unavailable (err {}), using software", ret);
                        hw_pix_fmt = ffi::AVPixelFormat::AV_PIX_FMT_NONE;
                        hw_device = std::ptr::null_mut();
                    }
                } else {
                    eprintln!("HW decode type not available, using software");
                }
            }
        }
        let dec = ctx.decoder().video()?;
        unsafe { if !hw_device.is_null() { ffi::av_buffer_unref(&mut hw_device); } }
        Some(dec)
    } else { None };

    let mut adec = if let Some(ai) = audio_index {
        let stream = ictx
            .stream(ai)
            .ok_or_else(|| anyhow!("audio stream missing"))?;
        let ctx = ff::codec::context::Context::from_parameters(stream.parameters())?;
        Some(ctx.decoder().audio()?)
    } else {
        None
    };

    let mut scaler: Option<Scaler> = None;
    let mut resampler: Option<ff::software::resampling::Context> = None;
    let out_channels_layout = ff::ChannelLayout::STEREO;
    let out_channels: u16 = 2;
    let out_rate: u32 = 48_000;

    let v_time_base = video_index
        .and_then(|i| ictx.stream(i))
        .map(|s| s.time_base());
    let a_time_base = audio_index
        .and_then(|i| ictx.stream(i))
        .map(|s| s.time_base());

    let mut clock_origin = Instant::now();
    let mut pause_started: Option<Instant> = None;
    let mut paused_accum = Duration::ZERO;
    let mut pts_offset_sec: f64 = 0.0;

    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }

        // Handle seek
        let seek_ms = seek_to_ms.swap(u64::MAX, Ordering::SeqCst);
        if seek_ms != u64::MAX {
            let ts = (seek_ms as i64).saturating_mul(1000); // AV_TIME_BASE units (us)
            let _ = ictx.seek(ts, ..ts);
            if let Some(ref mut d) = vdec {
                d.flush();
            }
            if let Some(ref mut d) = adec {
                d.flush();
            }
            pts_offset_sec = seek_ms as f64 / 1000.0;
            current_pts_ms.store(seek_ms, Ordering::SeqCst);
            clock_origin = Instant::now();
            paused_accum = Duration::ZERO;
            pause_started = None;
        }

        // Handle pause
        while paused.load(Ordering::SeqCst) {
            if stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            if pause_started.is_none() {
                pause_started = Some(Instant::now());
            }
            thread::sleep(Duration::from_millis(10));
        }
        if let Some(ps) = pause_started.take() {
            paused_accum += ps.elapsed();
        }

        let mut read_any = false;
        for (stream, packet) in ictx.packets() {
            read_any = true;
            if stop.load(Ordering::SeqCst) {
                return Ok(());
            }

            // Check for seek/pause inside packet loop too
            let seek_ms2 = seek_to_ms.load(Ordering::SeqCst);
            if seek_ms2 != u64::MAX {
                break;
            }
            while paused.load(Ordering::SeqCst) {
                if stop.load(Ordering::SeqCst) {
                    return Ok(());
                }
                if pause_started.is_none() {
                    pause_started = Some(Instant::now());
                }
                thread::sleep(Duration::from_millis(10));
            }
            if let Some(ps) = pause_started.take() {
                paused_accum += ps.elapsed();
            }

            if Some(stream.index()) == video_index {
                if let Some(ref mut dec) = vdec {
                    dec.send_packet(&packet)?;
                    let mut decoded = Video::empty();
                    while dec.receive_frame(&mut decoded).is_ok() {
                        // HW transfer if needed
                        let mut sw_frame = Video::empty();
                        let src_frame: &Video = unsafe {
                            if hw_pix_fmt != ffi::AVPixelFormat::AV_PIX_FMT_NONE && (*decoded.as_ptr()).format == hw_pix_fmt as i32 {
                                let mut tmp: *mut ffi::AVFrame = ffi::av_frame_alloc();
                                let ret = ffi::av_hwframe_transfer_data(tmp, decoded.as_ptr(), 0);
                                if ret < 0 {
                                    ffi::av_frame_free(&mut tmp);
                                    log::warn!("hwframe transfer failed: {}", ret);
                                    continue;
                                }
                                let dst = sw_frame.as_mut_ptr();
                                ffi::av_frame_unref(dst);
                                ffi::av_frame_move_ref(dst, tmp);
                                ffi::av_frame_free(&mut tmp);
                                &sw_frame
                            } else {
                                &decoded
                            }
                        };

                        let w = unsafe { (*src_frame.as_ptr()).width as u32 };
                        let h = unsafe { (*src_frame.as_ptr()).height as u32 };
                        let src_format = src_frame.format();
                        let (w, h) = if w == 0 || h == 0 { (dec.width(), dec.height()) } else { (w, h) };
                        let needs_new = scaler.as_ref().map(|s| {
                            s.input().format != src_format || s.input().width != w || s.input().height != h
                        }).unwrap_or(true);
                        if needs_new {
                            scaler = Some(Scaler::get(src_format, w, h, Pixel::RGBA, w, h, Flags::BILINEAR)?);
                        }
                        let sc = scaler.as_mut().unwrap();
                        let mut rgb = Video::empty();
                        sc.run(src_frame, &mut rgb)?;

                        let pts = decoded.timestamp().unwrap_or(0);
                        let pts_sec = if let Some(tb) = v_time_base {
                            pts as f64 * f64::from(tb.numerator()) / f64::from(tb.denominator())
                        } else {
                            pts_offset_sec
                        };
                        current_pts_ms.store((pts_sec.max(0.0) * 1000.0) as u64, Ordering::SeqCst);

                        let rgba = copy_rgba_plane(&rgb, w, h);
                        let frame = VideoFrame {
                            rgba,
                            width: w,
                            height: h,
                            pts_sec,
                        };

                        // pacing
                        let target = Duration::from_secs_f64((pts_sec - pts_offset_sec).max(0.0));
                        let elapsed = clock_origin.elapsed().saturating_sub(paused_accum);
                        if target > elapsed {
                            let sleep_dur = (target - elapsed).min(Duration::from_millis(100));
                            thread::sleep(sleep_dur);
                        }

                        if v_tx.send(frame).is_err() {
                            return Ok(());
                        }
                    }
                }
            } else if Some(stream.index()) == audio_index {
                if let Some(ref mut dec) = adec {
                    dec.send_packet(&packet)?;
                    let mut decoded = ff::util::frame::audio::Audio::empty();
                    while dec.receive_frame(&mut decoded).is_ok() {
                        let in_layout = dec.channel_layout();
                        let in_format = dec.format();
                        let in_rate = dec.rate();
                        let in_layout = if in_layout.channels() <= 0 {
                            ff::ChannelLayout::default(decoded.channels() as i32)
                        } else {
                            in_layout
                        };

                        let needs_resample = in_format
                            != ff::format::Sample::F32(ff::format::sample::Type::Packed)
                            || in_rate != out_rate
                            || in_layout.channels() != out_channels as i32;

                        let (samples, channels, rate, pts_sec) = if needs_resample {
                            let needs_new = resampler.is_none();
                            if needs_new {
                                resampler = Some(ff::software::resampling::Context::get(
                                    in_format,
                                    in_layout,
                                    in_rate,
                                    ff::format::Sample::F32(ff::format::sample::Type::Packed),
                                    out_channels_layout,
                                    out_rate,
                                )?);
                            }
                            let r = resampler.as_mut().unwrap();
                            let mut out = ff::util::frame::audio::Audio::empty();
                            let _ = r.run(&decoded, &mut out);
                            let n = out.samples() * out_channels as usize;
                            let data = out.data(0);
                            let samples = unsafe {
                                std::slice::from_raw_parts(data.as_ptr() as *const f32, n)
                            }
                            .to_vec();
                            let pts = decoded.timestamp().unwrap_or(0);
                            let pts_sec = if let Some(tb) = a_time_base {
                                pts as f64 * f64::from(tb.numerator()) / f64::from(tb.denominator())
                            } else {
                                0.0
                            };
                            (samples, out_channels, out_rate, pts_sec)
                        } else {
                            let n = decoded.samples() * decoded.channels() as usize;
                            let data = decoded.data(0);
                            let samples = unsafe {
                                std::slice::from_raw_parts(data.as_ptr() as *const f32, n)
                            }
                            .to_vec();
                            let pts = decoded.timestamp().unwrap_or(0);
                            let pts_sec = if let Some(tb) = a_time_base {
                                pts as f64 * f64::from(tb.numerator()) / f64::from(tb.denominator())
                            } else {
                                0.0
                            };
                            (samples, decoded.channels() as u16, in_rate, pts_sec)
                        };

                        if !samples.is_empty() {
                            let _ = a_tx.send(AudioChunk {
                                samples,
                                channels,
                                sample_rate: rate,
                                pts_sec,
                            });
                        }
                    }
                }
            }
        }

        if !read_any {
            // EOF: wait for seek or stop
            eof.store(true, Ordering::SeqCst);
            loop {
                if stop.load(Ordering::SeqCst) { return Ok(()); }
                let seek_ms = seek_to_ms.swap(u64::MAX, Ordering::SeqCst);
                if seek_ms != u64::MAX {
                    let ts = (seek_ms as i64).saturating_mul(1000);
                    let _ = ictx.seek(ts, ..ts);
                    if let Some(ref mut d) = vdec { d.flush(); }
                    if let Some(ref mut d) = adec { d.flush(); }
                    pts_offset_sec = seek_ms as f64 / 1000.0;
                    current_pts_ms.store(seek_ms, Ordering::SeqCst);
                    clock_origin = Instant::now();
                    paused_accum = Duration::ZERO;
                    pause_started = None;
                    eof.store(false, Ordering::SeqCst);
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
            continue;
        }
        // If we broke out of packet loop due to seek, outer loop will handle it.
    }

    eof.store(true, Ordering::SeqCst);
    Ok(())
}

fn copy_rgba_plane(frame: &Video, width: u32, height: u32) -> Vec<u8> {
    let stride = frame.stride(0) as usize;
    let w = width as usize;
    let h = height as usize;
    let row_bytes = w * 4;
    let data = frame.data(0);
    if stride == row_bytes {
        return data[..row_bytes * h].to_vec();
    }
    let mut out = vec![0u8; row_bytes * h];
    for y in 0..h {
        let src = y * stride;
        let dst = y * row_bytes;
        let end = (src + row_bytes).min(data.len());
        let copy_len = end.saturating_sub(src);
        out[dst..dst + copy_len].copy_from_slice(&data[src..end]);
    }
    out
}



