// CPAL and microphone samples stay on the Rust side. The callback never grows
// its buffer, touches the filesystem, or waits on the renderer or decoder.
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, Stream, StreamConfig};

const RATE: u32 = 16_000;
const SECONDS: usize = 60;
const LIMIT: usize = RATE as usize * SECONDS;

struct Mono {
    channels: usize,
    rate: u32,
    used: u32,
    sum: f32,
    pcm: Vec<i16>,
}

impl Mono {
    fn new(channels: u16, rate: u32) -> Result<Self, &'static str> {
        if !(1..=32).contains(&channels) || !(8_000..=384_000).contains(&rate) {
            return Err("format");
        }
        Ok(Self {
            channels: channels.into(),
            rate,
            used: 0,
            sum: 0.,
            pcm: Vec::with_capacity(LIMIT),
        })
    }

    // Integrate each channel-averaged frame over the overlapping 16 kHz
    // intervals. Carry the fractional interval across callbacks (e.g. 44.1 kHz).
    fn push<T: Sample>(&mut self, data: &[T])
    where
        f32: FromSample<T>,
    {
        for frame in data.chunks_exact(self.channels) {
            let x = frame.iter().map(|&v| v.to_sample::<f32>()).sum::<f32>() / self.channels as f32;
            let mut left = RATE;
            while left != 0 {
                if self.pcm.len() >= LIMIT {
                    return;
                }
                let take = left.min(self.rate - self.used);
                self.sum += x * take as f32;
                self.used += take;
                left -= take;
                if self.used == self.rate {
                    self.pcm.push((self.sum / self.rate as f32 * 32768.) as i16);
                    self.sum = 0.;
                    self.used = 0;
                }
            }
        }
    }
}

fn open<T: SizedSample>(
    device: &cpal::Device,
    config: StreamConfig,
    samples: Arc<Mutex<Mono>>,
    failed: Arc<AtomicBool>,
) -> Result<Stream, &'static str>
where
    f32: FromSample<T>,
{
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                if let Ok(mut mono) = samples.try_lock() {
                    mono.push(data);
                }
            },
            move |err| {
                if !matches!(
                    err.kind(),
                    cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
                ) {
                    failed.store(true, Ordering::Release);
                }
            },
            None,
        )
        .map_err(|_| "microphone")
}

// One blocking worker owns the device from open to drop. Only an explicit
// finish (or the deadline) returns audio. Losing the sender means discard it.
pub(super) fn record(
    stop: mpsc::Receiver<()>,
    started: impl FnOnce(),
) -> Result<Vec<i16>, &'static str> {
    let cancelled = || !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty));
    if cancelled() {
        return Err("cancelled");
    }
    let device = cpal::default_host()
        .default_input_device()
        .ok_or("microphone")?;
    let info = device.default_input_config().map_err(|_| "microphone")?;
    let samples = Arc::new(Mutex::new(Mono::new(info.channels(), info.sample_rate())?));
    let failed = Arc::new(AtomicBool::new(false));
    let fmt = info.sample_format();
    let cfg = info.into();
    macro_rules! stream {
        ($($format:ident: $t:ty),*) => { match fmt {
            $(SampleFormat::$format => open::<$t>(&device, cfg, samples.clone(), failed.clone())?,)*
            _ => return Err("format"),
        }};
    }
    let stream =
        stream!(F32: f32, F64: f64, I16: i16, I32: i32, I24: cpal::I24, U16: u16, U8: u8, I8: i8);
    if cancelled() {
        return Err("cancelled");
    }
    stream.play().map_err(|_| "microphone")?;
    started();
    let until = Instant::now() + Duration::from_secs(SECONDS as u64);
    loop {
        if failed.load(Ordering::Acquire) {
            return Err("microphone");
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match stop.recv_timeout(left.min(Duration::from_millis(100))) {
            Ok(()) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err("cancelled"),
            Err(mpsc::RecvTimeoutError::Timeout) => (),
        }
    }
    drop(stream);
    let pcm = std::mem::take(&mut samples.lock().map_err(|_| "microphone")?.pcm);
    if pcm.len() < RATE as usize / 4 {
        return Err("short");
    }
    Ok(pcm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_fractional_rate_is_chunk_independent_and_bounded() {
        for rate in [8_000, 16_000, 44_100, 48_000, 96_000] {
            let mut mono = Mono::new(2, rate).unwrap();
            for block in [0_i16, 16384].repeat(rate as usize).chunks(94) {
                mono.push(block);
            }
            assert_eq!(mono.pcm, vec![8192; RATE as usize]);
        }
        let mut mono = Mono::new(1, RATE).unwrap();
        mono.push(&vec![1.2_f32; LIMIT + 2]);
        assert_eq!(mono.pcm.len(), LIMIT);
        assert_eq!(mono.pcm[0], i16::MAX);
        assert!(Mono::new(0, RATE).is_err());
        assert!(Mono::new(1, 0).is_err());
    }

    #[test]
    fn cancelled_worker_does_not_access_a_device() {
        let (tx, rx) = mpsc::channel();
        drop(tx);
        assert_eq!(record(rx, || panic!()), Err("cancelled"));
    }
}
