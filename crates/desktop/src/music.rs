//! Music visualiser: listens to what the computer plays (through PipeWire) and turns it
//! into the 11 band levels of the display's built-in equaliser.

use std::f32::consts::TAU;
use std::io::Read;
use std::process::{Child, ChildStdout, Command as Process, Stdio};

use anyhow::Context;
use ipixel_protocol::command::{EQUALIZER_BAND_COUNT, EQUALIZER_MAXIMUM_LEVEL};

const SAMPLE_RATE: u32 = 22_050;
/// Samples per analysis window, about 46 ms.
pub const WINDOW_LENGTH: usize = 1024;
const LOWEST_FREQUENCY: f32 = 50.0;
const HIGHEST_FREQUENCY: f32 = 9_000.0;
/// Levels span this many decibels under the recent peak.
const DYNAMIC_RANGE_DECIBELS: f32 = 42.0;
/// How fast the remembered peak falls back, per window, in decibels.
const PEAK_DECAY_DECIBELS: f32 = 0.08;
/// Under this peak level the room is considered silent.
const SILENCE_DECIBELS: f32 = -20.0;

/// Mono audio of what the computer plays, as 16-bit samples.
pub struct SystemAudio {
    recorder: Child,
    output: ChildStdout,
}

impl SystemAudio {
    pub fn open() -> anyhow::Result<Self> {
        let mut recorder = Process::new("pw-record")
            .args(["--raw", "--channels", "1", "--format", "s16"])
            .args(["--rate", &SAMPLE_RATE.to_string()])
            .args(["-P", "{ stream.capture.sink = true }", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("starting pw-record (PipeWire tools)")?;
        let output = recorder.stdout.take().context("no pw-record output")?;
        Ok(Self { recorder, output })
    }

    /// Blocks until a full window of samples has arrived.
    pub fn read_window(&mut self) -> anyhow::Result<[f32; WINDOW_LENGTH]> {
        let mut bytes = [0u8; WINDOW_LENGTH * 2];
        self.output
            .read_exact(&mut bytes)
            .context("reading audio")?;
        let mut samples = [0.0; WINDOW_LENGTH];
        for (sample, pair) in samples.iter_mut().zip(bytes.as_chunks::<2>().0) {
            *sample = f32::from(i16::from_le_bytes(*pair)) / f32::from(i16::MAX);
        }
        Ok(samples)
    }
}

impl Drop for SystemAudio {
    fn drop(&mut self) {
        let _ = self.recorder.kill();
        let _ = self.recorder.wait();
    }
}

/// Turns sample windows into equaliser levels, adapting to the loudness.
pub struct BandAnalyzer {
    /// For each band, the DFT bins it sums.
    band_bins: Vec<std::ops::Range<usize>>,
    /// Hann window.
    taper: Vec<f32>,
    peak_decibels: f32,
}

impl Default for BandAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl BandAnalyzer {
    pub fn new() -> Self {
        let bin_width = SAMPLE_RATE as f32 / WINDOW_LENGTH as f32;
        let ratio = (HIGHEST_FREQUENCY / LOWEST_FREQUENCY).powf(1.0 / EQUALIZER_BAND_COUNT as f32);
        let band_bins = (0..EQUALIZER_BAND_COUNT)
            .map(|band| {
                let low = LOWEST_FREQUENCY * ratio.powi(band as i32);
                let high = low * ratio;
                let first = ((low / bin_width).floor() as usize).max(1);
                let last = ((high / bin_width).ceil() as usize).max(first + 1);
                first..last
            })
            .collect();
        let taper = (0..WINDOW_LENGTH)
            .map(|index| 0.5 - 0.5 * (TAU * index as f32 / (WINDOW_LENGTH - 1) as f32).cos())
            .collect();
        Self {
            band_bins,
            taper,
            peak_decibels: SILENCE_DECIBELS,
        }
    }

    pub fn levels(&mut self, samples: &[f32; WINDOW_LENGTH]) -> [u8; EQUALIZER_BAND_COUNT] {
        let tapered: Vec<f32> = samples
            .iter()
            .zip(&self.taper)
            .map(|(sample, weight)| sample * weight)
            .collect();
        let band_decibels: Vec<f32> = self
            .band_bins
            .iter()
            .map(|bins| {
                let power: f32 = bins.clone().map(|bin| bin_power(&tapered, bin)).sum();
                10.0 * (power / bins.len() as f32 + 1e-12).log10()
            })
            .collect();
        let loudest = band_decibels.iter().copied().fold(f32::MIN, f32::max);
        self.peak_decibels = (self.peak_decibels - PEAK_DECAY_DECIBELS)
            .max(loudest)
            .max(SILENCE_DECIBELS);
        let floor = self.peak_decibels - DYNAMIC_RANGE_DECIBELS;
        let mut levels = [0; EQUALIZER_BAND_COUNT];
        for (level, decibels) in levels.iter_mut().zip(band_decibels) {
            let share = ((decibels - floor) / DYNAMIC_RANGE_DECIBELS).clamp(0.0, 1.0);
            *level = (share * f32::from(EQUALIZER_MAXIMUM_LEVEL)).round() as u8;
        }
        levels
    }
}

/// Power of one DFT bin.
fn bin_power(samples: &[f32], bin: usize) -> f32 {
    let step = TAU * bin as f32 / samples.len() as f32;
    let (real, imaginary) =
        samples
            .iter()
            .enumerate()
            .fold((0.0, 0.0), |(real, imaginary), (index, sample)| {
                let angle = step * index as f32;
                (
                    real + sample * angle.cos(),
                    imaginary - sample * angle.sin(),
                )
            });
    real * real + imaginary * imaginary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_low_tone_lights_the_low_bands_most() {
        let mut analyzer = BandAnalyzer::new();
        let mut samples = [0.0; WINDOW_LENGTH];
        for (index, sample) in samples.iter_mut().enumerate() {
            *sample = 0.5 * (TAU * 80.0 * index as f32 / SAMPLE_RATE as f32).sin();
        }
        let levels = analyzer.levels(&samples);
        let loudest_band = levels
            .iter()
            .enumerate()
            .max_by_key(|(_, level)| **level)
            .map(|(band, _)| band);
        assert!(loudest_band.is_some_and(|band| band <= 1), "{levels:?}");
        assert!(levels[EQUALIZER_BAND_COUNT - 1] < levels[0]);
    }
}
