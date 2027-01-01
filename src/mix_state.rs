//! Per-song mixer and limiter state persisted in the `.ltstudio` `MIXS`
//! trailing chunk.
//!
//! Legacy projects without `MIXS` (and XM/MOD/S3M/IT/SID files) decode to
//! neutral defaults: 100% master/channel volume, centered pan, 100% width,
//! no mute/solo, limiter on at the default ceiling. That means opening another
//! song never inherits the previous song's mixer settings.

use crate::error::{format_err, Result};
use crate::model::{MixerState, Module};

const MIXS_VERSION: u8 = 1;

fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// True when the song's mixer/limiter state is neutral, so `MIXS` can be
/// omitted from saved projects.
pub fn mixer_is_default(module: &Module) -> bool {
    module.mixer.is_default()
}

/// Encode the mixer/limiter payload for a trailing `MIXS` chunk.
pub fn encode_mixer(module: &Module) -> Vec<u8> {
    let mix = module.mixer.clone().sanitized();
    let channels = module.channels.max(1);
    let mut out = Vec::with_capacity(11 + channels * 5);
    out.push(MIXS_VERSION);
    out.extend_from_slice(&(channels as u32).to_le_bytes());
    out.push(u8::from(mix.limiter_enabled));
    out.push(mix.master_volume);
    put_f32(&mut out, mix.limiter_ceiling);
    for i in 0..channels {
        out.push(mix.channel_volume[i]);
        out.push(mix.channel_pan[i]);
        out.push(mix.channel_width[i]);
        out.push(u8::from(mix.mute[i]));
        out.push(u8::from(mix.solo[i]));
    }
    out
}

/// Decode a `MIXS` chunk into `module.mixer`.
pub fn decode_mixer(data: &[u8], module: &mut Module) -> Result<()> {
    if data.len() < 8 {
        return format_err("truncated LoomTrak Studio mixer MIXS chunk");
    }
    let version = data[0];
    if version != MIXS_VERSION {
        return format_err(format!(
            "unsupported LoomTrak Studio mixer MIXS version {version}"
        ));
    }
    let header = 11usize;
    if data.len() < header {
        return format_err("truncated LoomTrak Studio mixer MIXS chunk");
    }
    let channels = u32::from_le_bytes([data[1], data[2], data[3], data[4]]) as usize;
    if channels == 0 {
        return format_err("invalid LoomTrak Studio mixer channel count");
    }
    let flag_pos = 5;
    let len_flag = data[flag_pos];
    if len_flag > 1 {
        return format_err(format!(
            "invalid LoomTrak Studio mixer limiter flag {len_flag}"
        ));
    }
    let master_volume = data[flag_pos + 1];
    let ceiling_pos = flag_pos + 2;
    let limiter_ceiling = f32::from_le_bytes([
        data[ceiling_pos],
        data[ceiling_pos + 1],
        data[ceiling_pos + 2],
        data[ceiling_pos + 3],
    ]);
    if !limiter_ceiling.is_finite() || !(0.05..=1.0).contains(&limiter_ceiling) {
        return format_err("invalid LoomTrak Studio mixer limiter ceiling");
    }
    let body = header
        .checked_add(channels.checked_mul(5).ok_or_else(|| {
            crate::error::Ft2Error::Format("LoomTrak Studio mixer size overflow".into())
        })?)
        .ok_or_else(|| {
            crate::error::Ft2Error::Format("LoomTrak Studio mixer size overflow".into())
        })?;
    if data.len() != body {
        return format_err("LoomTrak Studio mixer chunk length mismatch");
    }
    let mut mix = MixerState::for_channels(channels.max(module.channels.max(1)));
    mix.master_volume = master_volume;
    mix.limiter_enabled = len_flag != 0;
    mix.limiter_ceiling = limiter_ceiling;
    let mut pos = header;
    for i in 0..channels {
        let volume = data[pos];
        let pan = data[pos + 1];
        let width = data[pos + 2];
        let mute = data[pos + 3];
        let solo = data[pos + 4];
        pos += 5;
        if mute > 1 || solo > 1 {
            return format_err("invalid LoomTrak Studio mixer mute/solo flag");
        }
        mix.channel_volume[i] = volume;
        mix.channel_pan[i] = pan;
        mix.channel_width[i] = width;
        mix.mute[i] = mute != 0;
        mix.solo[i] = solo != 0;
    }
    module.mixer = mix.sanitized();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Module;

    #[test]
    fn default_mixer_is_omitted_and_non_default_roundtrips() {
        let mut m = Module::new(4);
        assert!(mixer_is_default(&m));
        assert!(!crate::project::encode_project(&m)
            .unwrap()
            .windows(4)
            .any(|w| w == b"MIXS"));

        m.mixer.master_volume = 65;
        m.mixer.channel_volume[1] = 145;
        m.mixer.channel_pan[2] = 30;
        m.mixer.channel_width[3] = 180;
        m.mixer.mute[0] = true;
        m.mixer.solo[2] = true;
        m.mixer.limiter_enabled = false;
        m.mixer.limiter_ceiling = 0.707_945_8;
        assert!(!mixer_is_default(&m));
        let bytes = crate::project::encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"MIXS"));
        let decoded = crate::project::parse_project(&bytes).unwrap();
        assert_eq!(decoded.mixer, m.mixer);

        let raw = encode_mixer(&m);
        let mut target = Module::new(4);
        decode_mixer(&raw, &mut target).unwrap();
        assert_eq!(target.mixer, m.mixer);
    }

    #[test]
    fn malformed_mixs_chunks_are_rejected() {
        let mut m = Module::new(4);
        m.mixer.master_volume = 50;
        let raw = encode_mixer(&m);
        assert!(decode_mixer(&raw[..4], &mut m).is_err());
        let mut bad_version = raw.clone();
        bad_version[0] = 9;
        assert!(decode_mixer(&bad_version, &mut m).is_err());
        let mut trailing = raw.clone();
        trailing.push(0);
        assert!(decode_mixer(&trailing, &mut m).is_err());
        let mut bad_flag = raw.clone();
        bad_flag[5] = 2;
        assert!(decode_mixer(&bad_flag, &mut m).is_err());
        let mut bad_ceiling = raw.clone();
        bad_ceiling[7..11].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode_mixer(&bad_ceiling, &mut m).is_err());
    }
}
