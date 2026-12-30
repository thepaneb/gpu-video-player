use anyhow::{Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

pub struct AudioOut {
    _stream: cpal::Stream,
    buffer: Arc<Mutex<VecDeque<f32>>>,
    pub channels: u16,
    pub sample_rate: u32,
    played_samples: Arc<AtomicU64>,
    pts_base_ms: Arc<AtomicU64>,
}

impl AudioOut {
    pub fn new() -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .context("no default audio output device")?;
        let config = device.default_output_config().context("no default output config")?;
        let channels = config.channels();
        let sample_rate = config.sample_rate().0;
        let buffer: Arc<Mutex<VecDeque<f32>>> = Arc::new(Mutex::new(VecDeque::with_capacity(48000)));
        let buf_clone = buffer.clone();
        let played_samples = Arc::new(AtomicU64::new(0));
        let played_clone = played_samples.clone();
        let channels_copy = channels as u64;
        let err_fn = |e| log::error!("audio stream error: {e}");

        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_output_stream(
                &config.into(),
                move |data: &mut [f32], _| fill_f32(data, &buf_clone, &played_clone, channels_copy),
                err_fn,
                None,
            )?,
            cpal::SampleFormat::I16 => device.build_output_stream(
                &config.into(),
                move |data: &mut [i16], _| fill_i16(data, &buf_clone, &played_clone, channels_copy),
                err_fn,
                None,
            )?,
            cpal::SampleFormat::U16 => device.build_output_stream(
                &config.into(),
                move |data: &mut [u16], _| fill_u16(data, &buf_clone, &played_clone, channels_copy),
                err_fn,
                None,
            )?,
            fmt => anyhow::bail!("unsupported sample format: {fmt:?}"),
        };

        stream.play()?;
        Ok(Self { _stream: stream, buffer, channels, sample_rate, played_samples, pts_base_ms: Arc::new(AtomicU64::new(0)) })
    }

    pub fn push_samples(&self, samples: &[f32]) {
        if let Ok(mut buf) = self.buffer.lock() {
            let max = (self.sample_rate as usize) * (self.channels as usize) * 2;
            if buf.len() + samples.len() > max {
                let drop_n = (buf.len() + samples.len()) - max;
                for _ in 0..drop_n.min(buf.len()) { buf.pop_front(); }
            }
            buf.extend(samples.iter().copied());
        }
    }

    pub fn clear(&self) {
        if let Ok(mut buf) = self.buffer.lock() { buf.clear(); }
    }

    pub fn reset_clock(&self, pts_ms: u64) {
        self.played_samples.store(0, Ordering::SeqCst);
        self.pts_base_ms.store(pts_ms, Ordering::SeqCst);
    }

    pub fn clock_ms(&self) -> u64 {
        let played = self.played_samples.load(Ordering::SeqCst);
        let base = self.pts_base_ms.load(Ordering::SeqCst);
        let frames = played / self.channels.max(1) as u64;
        base + (frames * 1000 / self.sample_rate.max(1) as u64)
    }
}

fn fill_f32(data: &mut [f32], buf: &Arc<Mutex<VecDeque<f32>>>, played: &Arc<AtomicU64>, _channels: u64) {
    if let Ok(mut b) = buf.lock() {
        let mut n = 0u64;
        for s in data.iter_mut() {
            if let Some(v) = b.pop_front() { *s = v; n += 1; }
            else { *s = 0.0; } // silence: don't advance clock
        }
        if n > 0 { played.fetch_add(n, Ordering::SeqCst); }
    } else {
        for s in data.iter_mut() { *s = 0.0; }
    }
}

fn fill_i16(data: &mut [i16], buf: &Arc<Mutex<VecDeque<f32>>>, played: &Arc<AtomicU64>, _channels: u64) {
    if let Ok(mut b) = buf.lock() {
        let mut n = 0u64;
        for s in data.iter_mut() {
            if let Some(v) = b.pop_front() { *s = (v.clamp(-1.0, 1.0) * i16::MAX as f32) as i16; n += 1; }
            else { *s = 0; }
        }
        if n > 0 { played.fetch_add(n, Ordering::SeqCst); }
    } else {
        for s in data.iter_mut() { *s = 0; }
    }
}

fn fill_u16(data: &mut [u16], buf: &Arc<Mutex<VecDeque<f32>>>, played: &Arc<AtomicU64>, _channels: u64) {
    if let Ok(mut b) = buf.lock() {
        let mut n = 0u64;
        for s in data.iter_mut() {
            if let Some(v) = b.pop_front() { *s = ((v.clamp(-1.0, 1.0) + 1.0) * 0.5 * u16::MAX as f32) as u16; n += 1; }
            else { *s = u16::MAX / 2; }
        }
        if n > 0 { played.fetch_add(n, Ordering::SeqCst); }
    } else {
        for s in data.iter_mut() { *s = u16::MAX / 2; }
    }
}
