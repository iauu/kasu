use realfft::{num_complex::Complex32, RealFftPlanner, RealToComplex};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum FftError {
    #[error("fft_size must be a power of two >= 2, got {0}")]
    InvalidFftSize(usize),
    #[error("smoothing must be finite and within [0, 1], got {0}")]
    InvalidSmoothing(f32),
    #[error("dB bounds must be finite with min < max, got min={min}, max={max}")]
    InvalidDbRange { min: f32, max: f32 },
    #[error("expected {expected} bins, got {got}")]
    BinCountMismatch { expected: usize, got: usize },
    #[error("FFT transform failed: {0}")]
    Transform(#[from] realfft::FftError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Rectangular,
    Hann,
    Blackman,
}

impl Window {
    fn weight(self, i: usize, n: usize) -> f32 {
        let phase = std::f32::consts::TAU * i as f32 / n as f32;
        match self {
            Self::Rectangular => 1.0,
            Self::Hann => 0.5 - 0.5 * phase.cos(),
            Self::Blackman => {
                const ALPHA: f32 = 0.16;
                (1.0 - ALPHA) / 2.0 - 0.5 * phase.cos() + (ALPHA / 2.0) * (2.0 * phase).cos()
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SpectrumConfig {
    pub fft_size: usize,
    pub window: Window,
    pub min_db: f32,
    pub max_db: f32,
}

impl Default for SpectrumConfig {
    fn default() -> Self {
        Self {
            fft_size: 1024,
            window: Window::Blackman,
            min_db: -100.0,
            max_db: -30.0,
        }
    }
}

pub struct FftAnalyzer {
    config: SpectrumConfig,
    plan: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    input: Vec<f32>,
    spectrum: Vec<Complex32>,
    magnitudes: Vec<f32>,
    levels: Vec<f32>,
}

impl FftAnalyzer {
    pub fn new(config: SpectrumConfig) -> Result<Self, FftError> {
        let n = config.fft_size;
        if n < 2 || !n.is_power_of_two() {
            return Err(FftError::InvalidFftSize(n));
        }
        if !config.min_db.is_finite() || !config.max_db.is_finite() || config.min_db >= config.max_db
        {
            return Err(FftError::InvalidDbRange {
                min: config.min_db,
                max: config.max_db,
            });
        }

        let mut planner = RealFftPlanner::<f32>::new();
        let plan = planner.plan_fft_forward(n);
        let window = (0..n).map(|i| config.window.weight(i, n)).collect();
        let input = plan.make_input_vec();
        let spectrum = plan.make_output_vec();
        let bins = n / 2;

        Ok(Self {
            config,
            plan,
            window,
            input,
            spectrum,
            magnitudes: vec![0.0; bins],
            levels: vec![0.0; bins],
        })
    }

    pub fn config(&self) -> SpectrumConfig {
        self.config
    }

    pub fn fft_size(&self) -> usize {
        self.config.fft_size
    }

    pub fn bins(&self) -> usize {
        self.fft_size() / 2
    }

    pub fn magnitudes(&self) -> &[f32] {
        &self.magnitudes
    }

    pub fn levels(&self) -> &[f32] {
        &self.levels
    }

    pub fn analyze(&mut self, samples: &[f32]) -> Result<&[f32], FftError> {
        let n = self.fft_size();
        let take = samples.len().min(n);
        let pad = n - take;
        let tail = &samples[samples.len() - take..];

        for (i, (dst, w)) in self.input.iter_mut().zip(&self.window).enumerate() {
            let sample = if i < pad { 0.0 } else { tail[i - pad] };
            *dst = sample * w;
        }

        self.plan.process(&mut self.input, &mut self.spectrum)?;

        let scale = 2.0 / n as f32;
        let db_span = self.config.max_db - self.config.min_db;

        for k in 0..self.bins() {
            let mut magnitude = self.spectrum[k].norm() * scale;
            if k == 0 {
                magnitude *= 0.5;
            }
            self.magnitudes[k] = magnitude;

            let db = 20.0 * magnitude.max(1e-9).log10();
            self.levels[k] = ((db - self.config.min_db) / db_span).clamp(0.0, 1.0);
        }

        Ok(&self.levels)
    }
}

pub struct Smoother {
    state: Vec<f32>,
}

impl Smoother {
    pub fn new(bins: usize) -> Self {
        Self {
            state: vec![0.0; bins],
        }
    }

    pub fn reset(&mut self) {
        self.state.fill(0.0);
    }

    pub fn state(&self) -> &[f32] {
        &self.state
    }

    pub fn apply(&mut self, data: &[f32], factor: f32) -> Result<&[f32], FftError> {
        if !factor.is_finite() || !(0.0..=1.0).contains(&factor) {
            return Err(FftError::InvalidSmoothing(factor));
        }
        if data.len() != self.state.len() {
            return Err(FftError::BinCountMismatch {
                expected: self.state.len(),
                got: data.len(),
            });
        }

        let keep = 1.0 - factor;
        for (state, &value) in self.state.iter_mut().zip(data) {
            *state = factor * *state + keep * value;
        }
        Ok(&self.state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, sample_rate: f32, n: usize, amplitude: f32) -> Vec<f32> {
        (0..n)
            .map(|i| (std::f32::consts::TAU * freq * i as f32 / sample_rate).sin() * amplitude)
            .collect()
    }

    fn peak_bin(mags: &[f32]) -> usize {
        mags.iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(i, _)| i)
            .unwrap()
    }

    #[test]
    fn rejects_invalid_config() {
        assert!(matches!(
            FftAnalyzer::new(SpectrumConfig { fft_size: 1000, ..Default::default() }),
            Err(FftError::InvalidFftSize(1000))
        ));
        assert!(matches!(
            FftAnalyzer::new(SpectrumConfig { fft_size: 0, ..Default::default() }),
            Err(FftError::InvalidFftSize(0))
        ));
        assert!(matches!(
            FftAnalyzer::new(SpectrumConfig { min_db: -30.0, max_db: -100.0, ..Default::default() }),
            Err(FftError::InvalidDbRange { .. })
        ));
    }

    #[test]
    fn defaults_have_half_the_fft_size_bins() {
        let analyzer = FftAnalyzer::new(SpectrumConfig::default()).unwrap();
        assert_eq!(analyzer.fft_size(), 1024);
        assert_eq!(analyzer.bins(), 512);
        assert_eq!(analyzer.magnitudes().len(), 512);
        assert_eq!(analyzer.levels().len(), 512);
    }

    #[test]
    fn silence_maps_to_zero() {
        let mut analyzer = FftAnalyzer::new(SpectrumConfig::default()).unwrap();
        let levels = analyzer.analyze(&vec![0.0; 1024]).unwrap();
        assert_eq!(levels.len(), 512);
        assert!(levels.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn sine_peaks_at_the_expected_bin() {
        let n = 1024usize;
        let sample_rate = 48_000.0f32;
        let expected = 40usize;
        let freq = expected as f32 * sample_rate / n as f32;
        let frame = sine(freq, sample_rate, n, 1.0);

        let mut analyzer = FftAnalyzer::new(SpectrumConfig::default()).unwrap();
        analyzer.analyze(&frame).unwrap();

        let peak = peak_bin(analyzer.magnitudes());
        assert!(peak.abs_diff(expected) <= 1, "peak at bin {peak}, expected {expected}");

        let levels = analyzer.levels();
        assert!(levels[expected] > 0.8, "peak level was {}", levels[expected]);
        assert!(levels[expected + 100] < 0.2);
    }

    #[test]
    fn short_input_is_zero_padded_without_panicking() {
        let mut analyzer = FftAnalyzer::new(SpectrumConfig::default()).unwrap();
        let levels = analyzer.analyze(&[0.0; 10]).unwrap();
        assert_eq!(levels.len(), 512);
        assert!(levels.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn long_input_uses_only_the_tail() {
        let n = 1024usize;
        let sample_rate = 48_000.0f32;
        let expected = 40usize;
        let freq = expected as f32 * sample_rate / n as f32;

        let mut frame = vec![0.0f32; n * 2];
        frame[n..].copy_from_slice(&sine(freq, sample_rate, n, 1.0));

        let mut analyzer = FftAnalyzer::new(SpectrumConfig::default()).unwrap();
        analyzer.analyze(&frame).unwrap();

        let peak = peak_bin(analyzer.magnitudes());
        assert!(peak.abs_diff(expected) <= 1, "peak at bin {peak}");
        assert!(analyzer.levels()[expected] > 0.8);
    }

    #[test]
    fn smoother_validates_input() {
        let mut smoother = Smoother::new(4);
        assert!(matches!(
            smoother.apply(&[0.0; 4], 1.5),
            Err(FftError::InvalidSmoothing(_))
        ));
        assert!(matches!(
            smoother.apply(&[0.0; 3], 0.5),
            Err(FftError::BinCountMismatch { expected: 4, got: 3 })
        ));
        let out = smoother.apply(&[1.0; 4], 0.0).unwrap();
        assert_eq!(out, &[1.0; 4]);
    }

    #[test]
    fn smoother_rises_towards_steady_state() {
        let n = 1024usize;
        let sample_rate = 48_000.0f32;
        let freq = 40.0 * sample_rate / n as f32;
        let frame = sine(freq, sample_rate, n, 0.01);

        let mut analyzer = FftAnalyzer::new(SpectrumConfig::default()).unwrap();
        let mut smoother = Smoother::new(analyzer.bins());

        let step = |analyzer: &mut FftAnalyzer, smoother: &mut Smoother| {
            let raw = analyzer.analyze(&frame).unwrap();
            smoother.apply(raw, 0.8).unwrap()[40]
        };

        let first = step(&mut analyzer, &mut smoother);
        let second = step(&mut analyzer, &mut smoother);
        let third = step(&mut analyzer, &mut smoother);
        assert!(first < second && second < third);

        smoother.reset();
        assert_eq!(smoother.state()[40], 0.0);
        assert_eq!(step(&mut analyzer, &mut smoother), first);
    }
}
