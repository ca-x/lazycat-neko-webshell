use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

use super::{Kind, Settings};

pub(super) struct Controls {
    kind: AtomicU8,
    volume: AtomicU8,
    cancelled: AtomicBool,
    failed: AtomicBool,
}

impl Controls {
    pub(super) fn new(settings: Settings) -> Self {
        Self {
            kind: AtomicU8::new(settings.kind as u8),
            volume: AtomicU8::new(settings.volume),
            cancelled: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        }
    }

    pub(super) fn update(&self, settings: Settings) {
        self.kind.store(settings.kind as u8, Ordering::Relaxed);
        self.volume.store(settings.volume, Ordering::Relaxed);
    }

    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub(super) fn failed(&self) -> bool {
        self.failed.load(Ordering::Acquire)
    }

    fn error(&self, kind: ErrorKind) {
        if !matches!(
            kind,
            ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged
        ) {
            self.failed.store(true, Ordering::Release);
        }
    }
}

// Procedural noise only. Keep all synthesis state in the callback, with no
// I/O, allocations, locks, samples from files or timers on the audio thread.
struct Noise {
    seed: u32,
    octaves: [f32; 12],
    frame: u32,
    brown: f32,
    gain: f32,
}

impl Noise {
    fn new() -> Self {
        Self {
            seed: 0x91e1_0da5,
            octaves: [0.; 12],
            frame: 0,
            brown: 0.,
            gain: 0.,
        }
    }

    fn white(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as i32 as f32 / 2_147_483_648.
    }

    fn sample(&mut self, kind: Kind) -> f32 {
        let white = self.white();
        match kind {
            Kind::White => white,
            Kind::Pink => {
                // Voss-McCartney: each successive octave changes half as often.
                self.frame = self.frame.wrapping_add(1);
                let index = self.frame.trailing_zeros() as usize;
                if index < self.octaves.len() {
                    self.octaves[index] = self.white();
                }
                (white + self.octaves.iter().sum::<f32>()) * 0.25
            }
            Kind::Brown => {
                // Leaky integration limits DC drift while emphasizing low frequencies.
                self.brown = 0.996 * self.brown + 0.08 * white;
                self.brown
            }
        }
    }

    fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        data: &mut [T],
        channels: usize,
        controls: &Controls,
    ) {
        let volume = controls.volume.load(Ordering::Relaxed);
        if volume == 0 || controls.cancelled.load(Ordering::Acquire) || controls.failed() {
            self.gain = 0.;
            data.fill(T::EQUILIBRIUM);
            return;
        }
        let kind = match controls.kind.load(Ordering::Relaxed) {
            n if n == Kind::Pink as u8 => Kind::Pink,
            n if n == Kind::Brown as u8 => Kind::Brown,
            _ => Kind::White,
        };
        let target = f32::from(volume) * 0.0015;
        for frame in data.chunks_mut(channels) {
            self.gain += (target - self.gain) * 0.005;
            frame.fill(T::from_sample(self.sample(kind).clamp(-2., 2.) * self.gain));
        }
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    controls: Arc<Controls>,
) -> Result<Stream, &'static str> {
    let channels = usize::from(config.channels);
    let mut noise = Noise::new();
    let errors = controls.clone();
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| noise.fill(data, channels, &controls),
            move |err| errors.error(err.kind()),
            None,
        )
        .map_err(|_| "output")
}

pub(super) fn open(controls: Arc<Controls>) -> Result<Stream, &'static str> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("output")?;
    let info = device.default_output_config().map_err(|_| "output")?;
    if !(1..=32).contains(&info.channels()) || !(8_000..=384_000).contains(&info.sample_rate()) {
        return Err("format");
    }
    macro_rules! stream {
        ($($format:ident: $t:ty),*) => { match info.sample_format() {
            $(SampleFormat::$format => build::<$t>(&device, info.into(), controls.clone())?,)*
            _ => return Err("format"),
        }};
    }
    let stream =
        stream!(F32: f32, F64: f64, I16: i16, I32: i32, I24: cpal::I24, U16: u16, U8: u8, I8: i8);
    if controls.cancelled.load(Ordering::Acquire) {
        return Err("cancelled");
    }
    stream.play().map_err(|_| "output")?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_bounded_dual_mono_and_progressively_darker() {
        let mut previous = f32::INFINITY;
        for kind in [Kind::White, Kind::Pink, Kind::Brown] {
            let controls = Controls::new(Settings {
                kind,
                volume: 100,
                minutes: 0,
            });
            let mut samples = vec![0_f32; 96_000];
            Noise::new().fill(&mut samples, 2, &controls);
            assert!(
                samples
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .all(|s| s[0] == s[1] && s[0].abs() <= 0.31)
            );
            // Successively lower first-difference energy, not three labels
            // for the same signal or simply quieter copies of white noise.
            let energy: f32 = samples.iter().map(|x| x * x).sum();
            assert!(energy > 10.);
            let delta = samples
                .windows(3)
                .map(|s| (s[2] - s[0]).powi(2))
                .sum::<f32>()
                / energy;
            assert!(delta < previous * 0.5);
            previous = delta;
        }
    }

    #[test]
    fn volume_and_fatal_errors_silence_the_next_buffer() {
        let controls = Controls::new(Settings::default());
        let mut noise = Noise::new();
        let mut data = [0_u16; 256];
        controls.error(ErrorKind::Xrun);
        controls.error(ErrorKind::DeviceChanged);
        noise.fill(&mut data, 1, &controls);
        assert!(data.iter().any(|n| *n != 32768));
        controls.update(Settings {
            volume: 0,
            ..Settings::default()
        });
        noise.fill(&mut data, 1, &controls);
        assert_eq!(data, [32768; 256]);
        controls.update(Settings::default());
        controls.error(ErrorKind::DeviceNotAvailable);
        noise.fill(&mut data, 1, &controls);
        assert!(controls.failed());
        assert_eq!(data, [32768; 256]);
    }
}
