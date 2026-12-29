use anyhow::{Context, Result};
use ffmpeg_next as ff;
use ff::format::Pixel;
use ff::media::Type;
use ff::software::scaling::{context::Context as Scaler, flag::Flags};
use ff::util::frame::video::Video;
use std::env;
use std::time::Instant;

fn main() -> Result<()> {
    let args: Vec<String> = env::args().collect();
    let path = args.get(1).context("usage: bench_decode <file> [max_frames]")?;
    let max_frames: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    ff::init()?;

    let mut ictx = ff::format::input(&path)?;
    let stream = ictx.streams().best(Type::Video).context("no video stream")?;
    let vi = stream.index();
    let tb = stream.time_base();
    let ctx = ff::codec::context::Context::from_parameters(stream.parameters())?;
    let mut dec = ctx.decoder().video()?;
    let codec_name = dec.codec().map(|c| c.name().to_string()).unwrap_or_default();

    let mut scaler: Option<Scaler> = None;
    let mut frames: usize = 0;
    let mut decode_ns: u128 = 0;
    let mut scale_ns: u128 = 0;
    let mut total_start = None;
    let mut last_pts: f64 = 0.0;

    for (stream, packet) in ictx.packets() {
        if stream.index() != vi { continue; }
        let t0 = Instant::now();
        dec.send_packet(&packet)?;
        let mut decoded = Video::empty();
        while dec.receive_frame(&mut decoded).is_ok() {
            let t1 = Instant::now();
            if total_start.is_none() { total_start = Some(Instant::now()); }
            let w = dec.width();
            let h = dec.height();
            let src_format = dec.format();
            let needs_new = scaler.as_ref().map(|s| s.input().format != src_format || s.input().width != w || s.input().height != h).unwrap_or(true);
            if needs_new {
                scaler = Some(Scaler::get(src_format, w, h, Pixel::RGBA, w, h, Flags::BILINEAR)?);
            }
            let sc = scaler.as_mut().unwrap();
            let mut rgb = Video::empty();
            let t2 = Instant::now();
            sc.run(&decoded, &mut rgb)?;
            let t3 = Instant::now();
            decode_ns += t1.duration_since(t0).as_nanos();
            scale_ns += t3.duration_since(t2).as_nanos();
            frames += 1;
            let pts = decoded.timestamp().unwrap_or(0);
            last_pts = pts as f64 * f64::from(tb.numerator()) / f64::from(tb.denominator());
            if max_frames > 0 && frames >= max_frames { break; }
        }
        if max_frames > 0 && frames >= max_frames { break; }
    }

    let total = total_start.map(|s| s.elapsed()).unwrap_or_default();
    let total_ms = total.as_secs_f64() * 1000.0;
    let fps = if total.as_secs_f64() > 0.0 { frames as f64 / total.as_secs_f64() } else { 0.0 };
    let decode_ms = decode_ns as f64 / 1_000_000.0;
    let scale_ms = scale_ns as f64 / 1_000_000.0;
    let avg_decode = if frames > 0 { decode_ms / frames as f64 } else { 0.0 };
    let avg_scale = if frames > 0 { scale_ms / frames as f64 } else { 0.0 };
    let rgba_mib = (frames as f64 * dec.width() as f64 * dec.height() as f64 * 4.0) / (1024.0*1024.0);
    let throughput = if total.as_secs_f64() > 0.0 { rgba_mib / total.as_secs_f64() } else { 0.0 };

    println!("file={}", path);
    println!("codec={}", codec_name);
    println!("size={}x{}", dec.width(), dec.height());
    println!("frames={}", frames);
    println!("last_pts_sec={:.3}", last_pts);
    println!("wall_ms={:.2}", total_ms);
    println!("decode_ms_total={:.2}", decode_ms);
    println!("scale_ms_total={:.2}", scale_ms);
    println!("avg_decode_ms={:.4}", avg_decode);
    println!("avg_scale_ms={:.4}", avg_scale);
    println!("decode_fps={:.2}", fps);
    println!("rgba_mib_total={:.2}", rgba_mib);
    println!("rgba_mib_per_s={:.2}", throughput);
    Ok(())
}
