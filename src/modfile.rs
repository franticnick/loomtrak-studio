//! ProTracker / FastTracker MOD loader.
//!
//! Supports 31-sample ProTracker-style MOD files with 4, 6, 8 or extended
//! channel counts (M.K., M!K!, 4CHN, 6CHN, 8CHN, FLT4, OCTA, NCHN/NNCH variants).

use std::fs;
use std::path::Path;

use crate::error::{format_err, Result};
use crate::model::*;

/// Standard ProTracker period table for 36 notes (C-1 .. B-3 in ProTracker
/// naming, which corresponds to FT2's C-2 .. B-4).
const MOD_PERIODS: [u16; 36] = [
    1712, 1616, 1524, 1440, 1356, 1280, 1208, 1140, 1076, 1016, 960, 907, 856, 808, 762, 720, 678,
    640, 604, 570, 538, 508, 480, 453, 428, 404, 381, 360, 339, 320, 302, 285, 269, 254, 240, 226,
];

fn be_u16(b: &[u8], off: usize) -> u16 {
    if off + 2 <= b.len() {
        u16::from_be_bytes([b[off], b[off + 1]])
    } else {
        0
    }
}

/// Decode a fixed-size, NUL-padded MOD name. Amiga ProTracker text is
/// ISO-8859-1, so accented sample and song names survive the import.
fn decode_mod_name(bytes: &[u8]) -> String {
    crate::text::decode_name(bytes, crate::text::NameCharset::Latin1)
}

/// Determine channel count from the 4-byte MOD signature.
pub fn channels_from_signature(sig: &[u8]) -> Option<usize> {
    if sig.len() < 4 {
        return None;
    }
    let s = std::str::from_utf8(sig).ok()?;
    match s {
        "M.K." | "M!K!" | "FLT4" | "4CHN" => Some(4),
        "6CHN" => Some(6),
        "8CHN" | "OCTA" => Some(8),
        _ => {
            let b = sig;
            // "NCHN" (5CHN .. 9CHN)
            if b[1] == b'C' && b[2] == b'H' && b[3] == b'N' && b[0].is_ascii_digit() {
                let ch = (b[0] - b'0') as usize;
                if (1..=9).contains(&ch) {
                    return Some(ch);
                }
            }
            // "NNCH" / "NNCN" (10CH .. 32CH)
            if b[2] == b'C'
                && (b[3] == b'H' || b[3] == b'N')
                && b[0].is_ascii_digit()
                && b[1].is_ascii_digit()
            {
                let ch = ((b[0] - b'0') * 10 + (b[1] - b'0')) as usize;
                if (10..=32).contains(&ch) {
                    return Some(ch);
                }
            }
            None
        }
    }
}

fn period_to_xm_note(period: u16) -> u8 {
    if period == 0 {
        return 0;
    }
    let mut best = 0usize;
    let mut best_diff = i32::MAX;
    for (i, &p) in MOD_PERIODS.iter().enumerate() {
        let diff = (p as i32 - period as i32).abs();
        if diff < best_diff {
            best_diff = diff;
            best = i;
        }
    }
    // ProTracker's C-1 (period 1712) is FT2's C-2 (XM note byte 25 = C-2).
    (25 + best).min(96) as u8
}

fn map_mod_effect(effect: u8, param: u8) -> (u8, u8) {
    match effect {
        0x0 => (FX_ARPEGGIO, param),
        0x1 => (FX_PORTA_UP, param),
        0x2 => (FX_PORTA_DOWN, param),
        0x3 => (FX_TONE_PORTA, param),
        0x4 => (FX_VIBRATO, param),
        0x5 => (FX_TONE_PORTA_VOL_SLIDE, param),
        0x6 => (FX_VIBRATO_VOL_SLIDE, param),
        0x7 => (FX_TREMOLO, param),
        0x8 => (FX_SET_PANNING, param),
        0x9 => (FX_SAMPLE_OFFSET, param),
        0xA => (FX_VOLUME_SLIDE, param),
        0xB => (FX_POSITION_JUMP, param),
        0xC => (FX_SET_VOLUME, param.min(64)),
        // XM and MOD both store Dxx as a BCD row number. The replayer performs
        // the BCD-to-row conversion at tick time, so the raw parameter is kept.
        0xD => (FX_PATTERN_BREAK, param),
        0xE => {
            // E8x (set panning) maps cleanly to effect 8xx in XM.
            if param >> 4 == 0x8 {
                (FX_SET_PANNING, (param & 0x0F) * 17)
            } else {
                (FX_EXTENDED, param)
            }
        }
        0xF => (FX_SET_SPEED, param),
        _ => (0, 0),
    }
}

struct ModSampleHeader {
    name: String,
    length_words: usize,
    finetune: i8,
    volume: u8,
    loop_start_words: usize,
    loop_len_words: usize,
}

fn parse_sample_headers(data: &[u8]) -> [ModSampleHeader; 31] {
    std::array::from_fn(|i| {
        let h = 20 + i * 30;
        let name = decode_mod_name(&data[h..h + 22]);
        let length_words = be_u16(data, h + 22) as usize;
        let fine_nibble = data[h + 24] & 0x0F;
        let finetune = if fine_nibble >= 8 {
            fine_nibble as i8 - 16
        } else {
            fine_nibble as i8
        };
        let volume = data[h + 25].min(64);
        let loop_start_words = be_u16(data, h + 26) as usize;
        let loop_len_words = be_u16(data, h + 28) as usize;
        ModSampleHeader {
            name,
            length_words,
            finetune,
            volume,
            loop_start_words,
            loop_len_words,
        }
    })
}

/// Parse a MOD file from bytes.
pub fn parse_mod(data: &[u8]) -> Result<Module> {
    if data.len() < 1084 {
        return format_err("file is too small to be a 31-sample MOD");
    }
    let sig = &data[1080..1084];
    let channels = channels_from_signature(sig).ok_or_else(|| {
        crate::error::Ft2Error::Unsupported(format!(
            "unrecognised MOD signature {:?} (31-sample ProTracker-style signatures are supported)",
            String::from_utf8_lossy(sig)
        ))
    })?;
    if channels == 0 || channels > MAX_CHANNELS {
        return format_err("MOD channel count out of range");
    }

    let title = decode_mod_name(&data[0..20]);
    let song_len = data[950] as usize;
    let restart = data[951] as usize;
    if song_len == 0 || song_len > 128 {
        return format_err(format!("invalid MOD song length {song_len}"));
    }

    // Sample headers live before the order list; parse them first so their total
    // byte length can be used to locate the sample data.
    let sample_headers = parse_sample_headers(data);
    let total_sample_bytes: usize = sample_headers
        .iter()
        .map(|s| s.length_words.saturating_mul(2))
        .fold(0usize, |a, b| a.saturating_add(b));

    // The MOD format has no pattern count field. The sample data normally
    // follows the patterns, and some files store extra unreferenced patterns
    // after the last order entry (e.g. "Crystals"). Derive the sample-data
    // start from the end of the file and the sample headers, then the number of
    // patterns from the remaining space. Fall back to the highest order + 1 for
    // truncated or unconventional files.
    const HEADER_END: usize = 1084;
    let pattern_bytes = 64 * channels * 4;
    let avail = data.len() - HEADER_END;
    let max_file_patterns = avail / pattern_bytes;
    if max_file_patterns == 0 {
        return format_err("MOD file has no complete patterns");
    }

    let mut orders: Vec<u16> = (0..song_len).map(|i| data[952 + i] as u16).collect();
    let highest_order = orders.iter().copied().max().unwrap_or(0) as usize;
    let needed_patterns = (highest_order + 1).clamp(1, MAX_PATTERNS);

    let mut num_patterns;
    let sample_pos;
    if total_sample_bytes > 0 && data.len() >= HEADER_END.saturating_add(total_sample_bytes) {
        let by_end = data.len() - total_sample_bytes;
        let span = by_end.saturating_sub(HEADER_END);
        let patterns_from_end = span / pattern_bytes;
        if patterns_from_end >= needed_patterns {
            num_patterns = patterns_from_end.min(MAX_PATTERNS);
            // Start sample data where the sample headers say it ends, even when
            // there is an unusual partial gap after the last whole pattern.
            sample_pos = by_end;
        } else {
            // Truncated or malformed: read as many patterns as the order list
            // needs and place sample data right after them.
            num_patterns = needed_patterns.min(max_file_patterns).max(1);
            sample_pos = HEADER_END + num_patterns * pattern_bytes;
        }
    } else if total_sample_bytes == 0 {
        // No sample data: any extra space after the patterns is ignored. Keep
        // all complete patterns present in the file (up to the limit).
        num_patterns = max_file_patterns
            .min(MAX_PATTERNS)
            .max(needed_patterns.min(max_file_patterns))
            .max(1);
        sample_pos = HEADER_END + num_patterns * pattern_bytes;
    } else {
        num_patterns = needed_patterns.min(max_file_patterns).max(1);
        sample_pos = HEADER_END + num_patterns * pattern_bytes;
    }
    if num_patterns == 0 {
        num_patterns = 1;
    }
    for o in &mut orders {
        if *o as usize >= num_patterns {
            *o = 0;
        }
    }

    // ---- Patterns -------------------------------------------------------
    let mut patterns = Vec::with_capacity(num_patterns);
    for p in 0..num_patterns {
        let mut pat = Pattern::new(DEFAULT_ROWS, channels);
        let base = HEADER_END + p * pattern_bytes;
        if base + pattern_bytes <= data.len() {
            for row in 0..64 {
                for ch in 0..channels {
                    let off = base + (row * channels + ch) * 4;
                    let b0 = data[off];
                    let b1 = data[off + 1];
                    let b2 = data[off + 2];
                    let b3 = data[off + 3];
                    let period = (((b0 & 0x0F) as u16) << 8) | b1 as u16;
                    let sample = (b0 & 0xF0) | (b2 >> 4);
                    let effect = b2 & 0x0F;
                    let param = b3;
                    let (xm_effect, xm_param) = map_mod_effect(effect, param);
                    let cell = Cell {
                        note: period_to_xm_note(period),
                        instrument: if sample > 0 && sample <= 31 {
                            sample
                        } else {
                            0
                        },
                        volume: 0,
                        effect: xm_effect,
                        param: if xm_effect == 0 && xm_param == 0 {
                            0
                        } else {
                            xm_param
                        },
                        ..Cell::default()
                    };
                    pat.set(row, ch, channels, cell);
                }
            }
        }
        patterns.push(pat);
    }

    // ---- Instruments / samples -----------------------------------------
    let mut module = Module::new(channels);
    module.playback_profile = PlaybackProfile::Mod;
    module.name = title;
    module.tracker = "MOD import".into();
    module.orders = orders;
    module.restart_pos = if restart < module.orders.len() {
        restart as u16
    } else {
        0
    };
    module.patterns = patterns;
    module.flags = 0; // MODs use Amiga periods
    module.speed = 6;
    module.bpm = 125;
    module.set_linear(false);

    let mut pos = sample_pos.min(data.len());
    for (i, header) in sample_headers.iter().enumerate() {
        let byte_len = header.length_words * 2;
        let end = pos.saturating_add(byte_len).min(data.len());
        let bytes = if pos < end { &data[pos..end] } else { &[][..] };
        pos = pos.saturating_add(byte_len);

        let mut sample = Sample {
            name: header.name.clone(),
            data: bytes.iter().map(|&b| b as i8 as f32 / 128.0).collect(),
            volume: header.volume,
            finetune: header.finetune * 16,
            panning: 128,
            rel_note: 0,
            loop_start: 0,
            loop_length: 0,
            loop_type: LoopType::None,
            bits: 8,
            generator: None,
        };
        let frames = sample.data.frames();
        let ls = header.loop_start_words * 2;
        let ll = header.loop_len_words * 2;
        if header.loop_len_words > 1 && frames > 0 && ls < frames {
            let available = frames - ls;
            if ll >= 2 && available >= 2 {
                sample.loop_start = ls as u32;
                sample.loop_length = ll.min(available) as u32;
                sample.loop_type = LoopType::Forward;
            }
        }
        let mut ins = Instrument::default();
        ins.name = if sample.name.is_empty() {
            format!("Sample {:02}", i + 1)
        } else {
            sample.name.clone()
        };
        ins.sample_map = [0; 96];
        ins.samples.push(sample);
        module.instruments[i] = ins;
    }

    module.sanitize();
    Ok(module)
}

pub fn load_mod(path: &Path) -> Result<Module> {
    let data = fs::read(path)?;
    let mut module = parse_mod(&data)?;
    module.path = Some(path.to_path_buf());
    module.modified = false;
    Ok(module)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_minimal_mod() -> Vec<u8> {
        // One 4-channel pattern (1024 bytes) followed by 64 bytes of sample data.
        let mut data = vec![0u8; 1084 + 64 * 4 * 4 + 64];
        data[0..5].copy_from_slice(b"Test!");
        // Sample 1: 32 words = 64 bytes, volume 64, no loop.
        let h = 20;
        data[h..h + 4].copy_from_slice(b"Kick");
        let len_words: u16 = 32;
        data[h + 22..h + 24].copy_from_slice(&len_words.to_be_bytes());
        data[h + 24] = 0;
        data[h + 25] = 64;
        // Song: one order, signature M.K.
        data[950] = 1;
        data[951] = 0;
        data[952] = 0;
        data[1080..1084].copy_from_slice(b"M.K.");
        // Pattern row 0 channel 0: sample 1, period 428 (C-3 ProTracker = C-4 FT2), effect A02.
        let p = 1084;
        data[p] = 0x01; // sample high nibble 0, period high 0
        data[p + 1] = 0xAC; // low 8 bits of 428 = 0x1AC
        data[p + 2] = 0x1A; // sample low nibble 1, effect A
        data[p + 3] = 0x02;
        // Sample data: ramp, immediately after the single pattern.
        let s = 1084 + 64 * 4 * 4;
        for i in 0..64 {
            data[s + i] = (i as i8).wrapping_mul(2) as u8;
        }
        data.truncate(s + 64);
        data
    }

    #[test]
    fn parse_basic_mod() {
        let data = build_minimal_mod();
        let m = parse_mod(&data).unwrap();
        assert_eq!(m.playback_profile, PlaybackProfile::Mod);
        assert_eq!(m.name, "Test!");
        assert_eq!(m.channels, 4);
        assert_eq!(m.orders, vec![0]);
        assert!(!m.linear());
        let cell = m.patterns[0].get(0, 0, 4);
        assert_eq!(cell.note, 49); // C-4
        assert_eq!(cell.instrument, 1);
        assert_eq!(cell.effect, FX_VOLUME_SLIDE);
        assert_eq!(cell.param, 0x02);
        let ins = &m.instruments[0];
        assert_eq!(ins.name, "Kick");
        assert_eq!(ins.samples.len(), 1);
        assert_eq!(ins.samples[0].data.frames(), 64);
        assert_eq!(ins.samples[0].volume, 64);
        assert_eq!(ins.samples[0].bits, 8);
        assert!((ins.samples[0].data.mono_slice().unwrap()[1] - 2.0 / 128.0).abs() < 1e-6);
    }

    #[test]
    fn pattern_count_uses_order_list_not_file_size() {
        // One pattern referenced by the order list, followed by 1024 bytes of
        // sample data (which is exactly the size of another pattern). The loader
        // must not mistake the sample data for a second pattern.
        let mut data = vec![0u8; 1084 + 64 * 4 * 4 + 1024];
        data[0..4].copy_from_slice(b"Test");
        let h = 20;
        data[h..h + 3].copy_from_slice(b"Big");
        data[h + 22..h + 24].copy_from_slice(&512u16.to_be_bytes()); // 512 words = 1024 bytes
        data[h + 25] = 64;
        data[950] = 1;
        data[952] = 0;
        data[1080..1084].copy_from_slice(b"M.K.");
        let p = 1084;
        data[p] = 0x01;
        data[p + 1] = 0xAC;
        data[p + 2] = 0x10; // sample 1
        let s = 1084 + 1024;
        for (i, b) in data[s..s + 1024].iter_mut().enumerate() {
            *b = (i as i8).wrapping_mul(3) as u8;
        }
        let m = parse_mod(&data).unwrap();
        assert_eq!(m.patterns.len(), 1);
        assert_eq!(m.orders, vec![0]);
        assert_eq!(m.instruments[0].samples.len(), 1);
        assert_eq!(m.instruments[0].samples[0].data.frames(), 1024);
        let cell = m.patterns[0].get(0, 0, 4);
        assert_eq!(cell.note, 49);
        assert_eq!(cell.instrument, 1);
    }

    #[test]
    fn pattern_break_param_is_kept_as_bcd() {
        let mut data = build_minimal_mod();
        // Change row 0 channel 0 effect to D63 (break to row 63, BCD 0x63).
        let p = 1084;
        data[p + 2] = 0x1D;
        data[p + 3] = 0x63;
        let m = parse_mod(&data).unwrap();
        let cell = m.patterns[0].get(0, 0, 4);
        assert_eq!(cell.effect, FX_PATTERN_BREAK);
        assert_eq!(cell.param, 0x63);
    }

    #[test]
    fn extra_unreferenced_patterns_before_sample_data() {
        // Three pattern slots in the file, but the order list only uses pattern 0.
        // Sample data follows all three patterns and must be decoded from there.
        let mut data = vec![0u8; 1084 + 3 * 1024 + 500];
        data[0..6].copy_from_slice(b"Extra!");
        let h = 20;
        data[h..h + 5].copy_from_slice(b"Bell!");
        data[h + 22..h + 24].copy_from_slice(&250u16.to_be_bytes()); // 250 words = 500 bytes
        data[h + 24] = 3; // finetune +3
        data[h + 25] = 48;
        data[h + 26..h + 28].copy_from_slice(&0u16.to_be_bytes());
        data[h + 28..h + 30].copy_from_slice(&0u16.to_be_bytes());
        data[950] = 1;
        data[952] = 0;
        data[1080..1084].copy_from_slice(b"M.K.");
        // Pattern 0 row 0: sample 1, period 428.
        data[1084] = 0x01;
        data[1084 + 1] = 0xAC;
        data[1084 + 2] = 0x10;
        let sample_start = 1084 + 3 * 1024;
        for (i, b) in data[sample_start..sample_start + 500]
            .iter_mut()
            .enumerate()
        {
            *b = ((i as f32 * 0.05).sin() * 100.0) as i8 as u8;
        }
        let m = parse_mod(&data).unwrap();
        assert_eq!(m.orders, vec![0]);
        assert_eq!(m.patterns.len(), 3);
        assert_eq!(m.instruments[0].samples[0].data.frames(), 500);
        assert_eq!(m.instruments[0].samples[0].finetune, 48);
        assert_eq!(m.instruments[0].samples[0].volume, 48);
        // First decoded sample value matches the byte at the computed sample start.
        let expected = (data[sample_start] as i8) as f32 / 128.0;
        assert!(
            (m.instruments[0].samples[0].data.mono_slice().unwrap()[0] - expected).abs() < 1e-7
        );
        let cell = m.patterns[0].get(0, 0, 4);
        assert_eq!(cell.note, 49);
        assert_eq!(cell.instrument, 1);
    }

    #[test]
    fn signatures() {
        assert_eq!(channels_from_signature(b"M.K."), Some(4));
        assert_eq!(channels_from_signature(b"6CHN"), Some(6));
        assert_eq!(channels_from_signature(b"8CHN"), Some(8));
        assert_eq!(channels_from_signature(b"16CN"), Some(16));
        assert_eq!(channels_from_signature(b"FLT4"), Some(4));
        assert_eq!(channels_from_signature(b"XXXX"), None);
    }
}
