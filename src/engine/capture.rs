//! Offline capture hooks used by mix analysis.
//!
//! Live playback leaves these disabled with zero per-frame capture work beyond
//! one `Option` check. Offline analysis can record the pre-limiter master and
//! isolated pre-master channel stems in a single render pass instead of
//! re-rendering the whole song once per channel.

use super::*;
use crate::master_fx::{delay_bus_config, reverb_bus_config, MasterFxDsp};
use crate::model::MasterFx;

/// One drained block of captured audio (interleaved stereo).
pub(crate) struct CapturedBlock {
    pub channels: Vec<(usize, Vec<f32>)>,
    /// Pre-limiter master signal before the limiter clamp (unclamped).
    pub raw: Vec<f32>,
}

impl CapturedBlock {
    /// Clamp captured audio to the first `frames` stereo frames.
    pub(crate) fn truncate_frames(&mut self, frames: usize) {
        let samples = frames.saturating_mul(2);
        self.raw.truncate(samples);
        for (_, pcm) in &mut self.channels {
            pcm.truncate(samples);
        }
    }
}

struct CaptureChannel {
    ch: usize,
    out: Vec<f32>,
    send_a: f32,
    send_b: f32,
    delay_cfg: Option<MasterFx>,
    reverb_cfg: Option<MasterFx>,
    delay_return: f32,
    reverb_return: f32,
    delay: Option<MasterFxDsp>,
    reverb: Option<MasterFxDsp>,
    /// Last direct (pre-send) master-scaled frame, for the engine's short
    /// end-of-song stop fade.
    last_direct: (f32, f32),
    fade_left: u32,
    fade_total: u32,
    prev_valid: bool,
}

pub(crate) struct OfflineCapture {
    channels: Vec<CaptureChannel>,
    capture_raw: bool,
    raw: Vec<f32>,
}

impl Engine {
    /// Enable per-channel solo-premaster and/or pre-limiter capture for the
    /// next offline render. Channel outputs include channel FX and per-channel
    /// send-bus returns, with Master FX and the limiter bypassed, matching what
    /// an isolated pre-master channel render produces.
    pub(crate) fn begin_offline_capture(&mut self, channels: &[usize], capture_raw: bool) {
        let mut wanted: Vec<usize> = channels
            .iter()
            .copied()
            .filter(|&ch| ch < self.module.channels)
            .collect();
        wanted.sort_unstable();
        wanted.dedup();
        let buses = self.module.send_buses;
        let capture_channels = wanted
            .into_iter()
            .map(|ch| {
                let send_a = self
                    .module
                    .channel_send_a
                    .get(ch)
                    .copied()
                    .unwrap_or(0)
                    .min(100) as f32
                    / 100.0;
                let send_b = self
                    .module
                    .channel_send_b
                    .get(ch)
                    .copied()
                    .unwrap_or(0)
                    .min(100) as f32
                    / 100.0;
                let delay_cfg =
                    (buses.delay.enabled && send_a > 0.0).then(|| delay_bus_config(&buses.delay));
                let reverb_cfg = (buses.reverb.enabled && send_b > 0.0)
                    .then(|| reverb_bus_config(&buses.reverb));
                let delay = delay_cfg.as_ref().map(|_| MasterFxDsp::new(self.mix_rate));
                let reverb = reverb_cfg.as_ref().map(|_| MasterFxDsp::new(self.mix_rate));
                CaptureChannel {
                    ch,
                    out: Vec::new(),
                    send_a,
                    send_b,
                    delay_cfg,
                    reverb_cfg,
                    delay_return: buses.delay.return_level.min(100) as f32 / 100.0,
                    reverb_return: buses.reverb.return_level.min(100) as f32 / 100.0,
                    delay,
                    reverb,
                    last_direct: (0.0, 0.0),
                    fade_left: 0,
                    fade_total: 0,
                    prev_valid: false,
                }
            })
            .collect();
        self.offline_capture = Some(OfflineCapture {
            channels: capture_channels,
            capture_raw,
            raw: Vec::new(),
        });
    }

    pub(crate) fn end_offline_capture(&mut self) {
        self.offline_capture = None;
    }

    /// Drain the audio captured since the previous call.
    pub(crate) fn take_offline_capture_block(&mut self) -> Option<CapturedBlock> {
        let cap = self.offline_capture.as_mut()?;
        let raw = std::mem::take(&mut cap.raw);
        let channels = cap
            .channels
            .iter_mut()
            .map(|cc| (cc.ch, std::mem::take(&mut cc.out)))
            .collect();
        Some(CapturedBlock { channels, raw })
    }

    /// Capture one output frame. `chan_valid` is false for frames rendered
    /// after the transport ended inside the same audio block, where channel
    /// direct inputs are silent but bus tails still ring out.
    pub(super) fn capture_offline_frame(&mut self, chan_valid: bool) {
        let Some(cap) = self.offline_capture.as_mut() else {
            return;
        };
        let master = self.master_volume as f32 / 100.0;
        let bpm = self.bpm.clamp(MIN_BPM as u32, MAX_BPM as u32) as u16;
        let prelim = self.last_prelim;
        if cap.capture_raw {
            cap.raw.push(prelim.0);
            cap.raw.push(prelim.1);
        }
        let fade_frames =
            ((self.mix_rate.max(8000) as f32 * STOP_FADE_SECS).round() as u32).max(64);
        for cc in &mut cap.channels {
            let (pl, pr) = if chan_valid {
                (
                    self.mix_chan_l.get(cc.ch).copied().unwrap_or(0.0),
                    self.mix_chan_r.get(cc.ch).copied().unwrap_or(0.0),
                )
            } else {
                (0.0, 0.0)
            };
            let mut direct = (pl * master, pr * master);
            if chan_valid {
                cc.last_direct = direct;
                cc.fade_left = 0;
                cc.fade_total = 0;
                cc.prev_valid = true;
            } else {
                if cc.prev_valid {
                    cc.prev_valid = false;
                    let (ld_l, ld_r) = cc.last_direct;
                    if ld_l.abs() + ld_r.abs() >= 1e-4 {
                        cc.fade_left = fade_frames;
                        cc.fade_total = fade_frames;
                    }
                }
                if cc.fade_left > 1 {
                    let gain = cc.fade_left as f32 / cc.fade_total as f32;
                    direct = (cc.last_direct.0 * gain, cc.last_direct.1 * gain);
                    cc.fade_left -= 1;
                } else {
                    cc.fade_left = 0;
                    cc.fade_total = 0;
                }
            }
            let mut l = direct.0;
            let mut r = direct.1;
            if let (Some(cfg), Some(dsp)) = (&cc.delay_cfg, cc.delay.as_mut()) {
                let sl = pl * cc.send_a;
                let sr = pr * cc.send_a;
                if sl != 0.0 || sr != 0.0 || dsp.has_tail() {
                    let (wl, wr) = dsp.process_wet(sl, sr, cfg, bpm);
                    let gain = master * cc.delay_return;
                    l += wl * gain;
                    r += wr * gain;
                }
            }
            if let (Some(cfg), Some(dsp)) = (&cc.reverb_cfg, cc.reverb.as_mut()) {
                let sl = pl * cc.send_b;
                let sr = pr * cc.send_b;
                if sl != 0.0 || sr != 0.0 || dsp.has_tail() {
                    let (wl, wr) = dsp.process_wet(sl, sr, cfg, bpm);
                    let gain = master * cc.reverb_return;
                    l += wl * gain;
                    r += wr * gain;
                }
            }
            // A limiter-bypassed pre-master render still clamps to ±1.0 in
            // `LookaheadLimiter::process`.
            cc.out.push(l.clamp(-1.0, 1.0));
            cc.out.push(r.clamp(-1.0, 1.0));
        }
    }
}
