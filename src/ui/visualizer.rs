//! VIS screen: triggered per-channel oscilloscopes, an LED spectrum analyzer
//! with peak hold, and a stereo vectorscope with correlation meter. The
//! spectrum state also feeds the deck's mini analyzer.
//!
//! Ported from ShAIWhisperer's LoomTrak Studio fork (MIT), without the CRT panel.

use crate::engine::{Engine, VisTap, VIS_LEN};

/// Number of spectrum analyzer bars.
pub const SPECTRUM_BARS: usize = 40;
const FFT_N: usize = VIS_LEN;
const SPEC_LO_HZ: f32 = 30.0;
const SPEC_HI_HZ: f32 = 18_000.0;
const SPEC_FLOOR_DB: f32 = -66.0;
/// Frames a peak cap holds before it starts to fall.
const PEAK_HOLD_FRAMES: u16 = 28;

/// Per-channel trace colours (cycled).
const CHANNEL_COLORS: [u32; 8] = [
    0x55FF7A, 0x55E6FF, 0xFFE15A, 0xFF6EE6, 0xFF9F45, 0x8C9CFF, 0xFF6464, 0xC8FF5A,
];

pub fn channel_color(ch: usize) -> u32 {
    CHANNEL_COLORS[ch % CHANNEL_COLORS.len()]
}

/// Analyzer state that persists between frames (FFT tables, smoothed bars,
/// peak caps). Updated once per UI frame by [`VisState::update`].
pub struct VisState {
    window: Vec<f32>,
    window_gain: f32,
    twiddle: Vec<(f32, f32)>,
    re: Vec<f32>,
    im: Vec<f32>,
    pub bars: [f32; SPECTRUM_BARS],
    pub peaks: [f32; SPECTRUM_BARS],
    peak_age: [u16; SPECTRUM_BARS],
    /// Stereo correlation (-1 = out of phase, +1 = mono), smoothed.
    pub correlation: f32,
    last_pos: usize,
}

impl Default for VisState {
    fn default() -> Self {
        Self::new()
    }
}

impl VisState {
    pub fn new() -> Self {
        let window: Vec<f32> = (0..FFT_N)
            .map(|i| {
                let x = i as f32 / (FFT_N - 1) as f32;
                0.5 - 0.5 * (std::f32::consts::TAU * x).cos()
            })
            .collect();
        let window_gain = window.iter().sum::<f32>() * 0.5;
        let twiddle = (0..FFT_N / 2)
            .map(|k| {
                let a = -std::f32::consts::TAU * k as f32 / FFT_N as f32;
                (a.cos(), a.sin())
            })
            .collect();
        VisState {
            window,
            window_gain,
            twiddle,
            re: vec![0.0; FFT_N],
            im: vec![0.0; FFT_N],
            bars: [0.0; SPECTRUM_BARS],
            peaks: [0.0; SPECTRUM_BARS],
            peak_age: [0; SPECTRUM_BARS],
            correlation: 1.0,
            last_pos: usize::MAX,
        }
    }

    /// Refresh the analyzer from the engine's stereo tap.
    pub fn update(&mut self, eng: &Engine) {
        let tap = &eng.vis;
        let fresh = tap.pos != self.last_pos;
        self.last_pos = tap.pos;
        let mut target = [0.0f32; SPECTRUM_BARS];
        if fresh {
            let mut left = vec![0.0f32; FFT_N];
            let mut right = vec![0.0f32; FFT_N];
            VisTap::latest(&tap.left, tap.pos, &mut left);
            VisTap::latest(&tap.right, tap.pos, &mut right);
            for i in 0..FFT_N {
                self.re[i] = (left[i] + right[i]) * 0.5 * self.window[i];
                self.im[i] = 0.0;
            }
            fft_in_place(&mut self.re, &mut self.im, &self.twiddle);
            spectrum_bars(
                &self.re,
                &self.im,
                self.window_gain,
                eng.mix_rate as f32,
                &mut target,
            );
            // Correlation over the most recent ~1024 samples.
            let n = FFT_N / 2;
            let (mut lr, mut ll, mut rr) = (0.0f32, 0.0f32, 0.0f32);
            for i in FFT_N - n..FFT_N {
                lr += left[i] * right[i];
                ll += left[i] * left[i];
                rr += right[i] * right[i];
            }
            let c = if ll > 1e-7 && rr > 1e-7 {
                (lr / (ll * rr).sqrt()).clamp(-1.0, 1.0)
            } else {
                1.0
            };
            self.correlation += (c - self.correlation) * 0.25;
        }
        for b in 0..SPECTRUM_BARS {
            // Instant attack, smooth fall.
            let t = target[b];
            self.bars[b] = if t > self.bars[b] {
                t
            } else {
                (self.bars[b] - 0.022).max(t)
            };
            if self.bars[b] >= self.peaks[b] {
                self.peaks[b] = self.bars[b];
                self.peak_age[b] = 0;
            } else if self.peak_age[b] < PEAK_HOLD_FRAMES {
                self.peak_age[b] += 1;
            } else {
                self.peaks[b] = (self.peaks[b] - 0.012).max(self.bars[b]);
            }
        }
    }
}

/// Iterative radix-2 Cooley-Tukey FFT (`re.len()` must be a power of two and
/// `twiddle` hold `len/2` entries of `e^{-2πik/len}`).
pub fn fft_in_place(re: &mut [f32], im: &mut [f32], twiddle: &[(f32, f32)]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n && twiddle.len() == n / 2);
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let half = len / 2;
        let step = n / len;
        for start in (0..n).step_by(len) {
            for k in 0..half {
                let (wr, wi) = twiddle[k * step];
                let a = start + k;
                let b = a + half;
                let tr = re[b] * wr - im[b] * wi;
                let ti = re[b] * wi + im[b] * wr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// Fold FFT magnitudes into log-spaced bars normalized to 0..=1.
fn spectrum_bars(re: &[f32], im: &[f32], gain: f32, rate: f32, out: &mut [f32; SPECTRUM_BARS]) {
    let n = re.len();
    let nyq = rate * 0.5;
    let hi = SPEC_HI_HZ.min(nyq * 0.98);
    let bin_hz = rate / n as f32;
    let ratio = (hi / SPEC_LO_HZ).ln();
    for (b, o) in out.iter_mut().enumerate() {
        let f0 = SPEC_LO_HZ * (ratio * b as f32 / SPECTRUM_BARS as f32).exp();
        let f1 = SPEC_LO_HZ * (ratio * (b + 1) as f32 / SPECTRUM_BARS as f32).exp();
        let k0 = ((f0 / bin_hz).floor() as usize).clamp(1, n / 2 - 1);
        let k1 = ((f1 / bin_hz).ceil() as usize).clamp(k0 + 1, n / 2);
        let mut mag = 0.0f32;
        for k in k0..k1 {
            mag = mag.max((re[k] * re[k] + im[k] * im[k]).sqrt());
        }
        let amp = mag / gain.max(1e-9);
        let fc = (f0 * f1).sqrt();
        // +3 dB/octave tilt around 1 kHz so typical music reads level.
        let tilt = 3.0 * (fc / 1000.0).log2();
        let db = 20.0 * amp.max(1e-9).log10() + tilt;
        *o = ((db - SPEC_FLOOR_DB) / -SPEC_FLOOR_DB).clamp(0.0, 1.0);
    }
}

/// Grid shape for `n` channel scopes.
pub fn scope_grid(n: usize) -> (usize, usize) {
    let cols = match n {
        0..=4 => n.max(1),
        5..=8 => 4,
        _ => 8,
    };
    (cols, n.max(1).div_ceil(cols))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_finds_a_pure_tone() {
        let mut vis = VisState::new();
        let rate = 44100.0f32;
        let hz = 1000.0f32;
        for i in 0..FFT_N {
            let s = (std::f32::consts::TAU * hz * i as f32 / rate).sin();
            vis.re[i] = s * vis.window[i];
            vis.im[i] = 0.0;
        }
        let mut re = vis.re.clone();
        let mut im = vis.im.clone();
        fft_in_place(&mut re, &mut im, &vis.twiddle);
        let bin = (hz / (rate / FFT_N as f32)).round() as usize;
        let mag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt();
        let peak_bin = (1..FFT_N / 2)
            .max_by(|&a, &b| mag(a).total_cmp(&mag(b)))
            .unwrap();
        assert!(
            peak_bin.abs_diff(bin) <= 1,
            "peak at {peak_bin}, expected {bin}"
        );
        // Full-scale sine normalizes to ~0 dB.
        let amp = mag(peak_bin) / vis.window_gain;
        assert!((0.8..1.1).contains(&amp), "amplitude {amp}");
        let mut bars = [0.0; SPECTRUM_BARS];
        spectrum_bars(&re, &im, vis.window_gain, rate, &mut bars);
        let loudest = (0..SPECTRUM_BARS)
            .max_by(|&a, &b| bars[a].total_cmp(&bars[b]))
            .unwrap();
        let ratio = (SPEC_HI_HZ / SPEC_LO_HZ).ln();
        let expect = ((hz / SPEC_LO_HZ).ln() / ratio * SPECTRUM_BARS as f32) as usize;
        assert!(loudest.abs_diff(expect) <= 1, "bar {loudest} vs {expect}");
        assert!(bars[0] < 0.3, "low bars stay quiet");
    }

    #[test]
    fn scope_grid_shapes() {
        assert_eq!(scope_grid(1), (1, 1));
        assert_eq!(scope_grid(4), (4, 1));
        assert_eq!(scope_grid(8), (4, 2));
        assert_eq!(scope_grid(12), (8, 2));
        assert_eq!(scope_grid(32), (8, 4));
    }
}
