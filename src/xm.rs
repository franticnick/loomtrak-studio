//! FastTracker II Extended Module (.xm) reader and writer.
//!
//! Layout reference: the official XM format specification (version 0x0104) and
//! the field sizes used by FastTracker II. No third-party source code is used.

use std::fs;
use std::path::Path;

use crate::error::{format_err, Ft2Error, Result};
use crate::model::*;
use crate::text;

const XM_SIGNATURE: &[u8; 17] = b"Extended Module: ";
const XM_EOF: u8 = 0x1A;
#[cfg(test)]
const XM_VERSION_104: u16 = 0x0104;
#[cfg(test)]
const XM_HEADER_SIZE: u32 = 276;
#[cfg(test)]
const XM_INSTRUMENT_HEADER_SIZE: u32 = 263;
#[cfg(test)]
const XM_SAMPLE_HEADER_SIZE: u32 = 40;
const XM_MAX_SAMPLE_BYTES: usize = 64 * 1024 * 1024;
const XM_MAX_CHANNELS: u16 = 32;
const XM_MAX_INSTRUMENTS: usize = 128;

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn seek(&mut self, pos: usize) {
        self.pos = pos.min(self.data.len());
    }

    fn skip(&mut self, n: usize) {
        self.pos = self.pos.saturating_add(n).min(self.data.len());
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.remaining() < n {
            return format_err(format!(
                "unexpected end of file at offset {} (need {} bytes, have {})",
                self.pos,
                n,
                self.remaining()
            ));
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn take_available(&mut self, n: usize) -> &'a [u8] {
        let n = n.min(self.remaining());
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        s
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

fn read_u16(b: &[u8], off: usize) -> u16 {
    if off + 2 <= b.len() {
        u16::from_le_bytes([b[off], b[off + 1]])
    } else {
        0
    }
}

fn read_u32(b: &[u8], off: usize) -> u32 {
    if off + 4 <= b.len() {
        u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
    } else {
        0
    }
}

/// Decode an XM fixed-length text field (FT2 writes code page 437): stop at
/// NUL, trim trailing spaces, keep accented characters readable.
fn decode_name(bytes: &[u8]) -> String {
    text::decode_name(bytes, text::NameCharset::Cp437)
}

fn decode_sample_data(bytes: &[u8], sixteen_bit: bool) -> Vec<f32> {
    if sixteen_bit {
        let mut out = Vec::with_capacity(bytes.len() / 2);
        let mut acc: i16 = 0;
        for chunk in bytes.as_chunks::<2>().0 {
            let delta = i16::from_le_bytes([chunk[0], chunk[1]]);
            acc = acc.wrapping_add(delta);
            out.push(acc as f32 / 32768.0);
        }
        out
    } else {
        let mut out = Vec::with_capacity(bytes.len());
        let mut acc: i8 = 0;
        for &b in bytes {
            acc = acc.wrapping_add(b as i8);
            out.push(acc as f32 / 128.0);
        }
        out
    }
}

/// Interleave the left and right non-interleaved delta-decoded channels of a
/// ModPlug/OpenMPT stereo XM sample into `[L, R, ...]` frames.
fn interleave_stereo(left: &[f32], right: &[f32]) -> Vec<f32> {
    let frames = left.len().min(right.len());
    let mut out = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        out.push(left[i]);
        out.push(right[i]);
    }
    out
}

/// Parse an XM file from bytes.
pub fn parse_xm(data: &[u8]) -> Result<Module> {
    parse_xm_with_notes(data).map(|(module, _)| module)
}

/// Parse an XM file, also reporting converted, unsupported or left-out
/// samples (readable from Song Info -> NOTES).
pub fn parse_xm_with_notes(data: &[u8]) -> Result<(Module, Vec<String>)> {
    let mut notes: Vec<String> = Vec::new();
    let module = parse_xm_inner(data, &mut notes)?;
    Ok((module, notes))
}

fn parse_xm_inner(data: &[u8], notes: &mut Vec<String>) -> Result<Module> {
    if data.len() < 80 {
        return format_err("file is too small to be an XM module");
    }
    if &data[0..17] != XM_SIGNATURE {
        return format_err("missing 'Extended Module: ' signature");
    }
    let name = decode_name(&data[17..37]);
    if data[37] != XM_EOF {
        // A handful of broken files omit the DOS EOF marker; do not reject them.
    }
    let tracker = decode_name(&data[38..58]);
    let version = read_u16(data, 58);
    let header_size = read_u32(data, 60);

    let mut r = Reader::new(data);
    r.seek(64);
    let song_length = r.u16()? as usize;
    let restart_pos = r.u16()?;
    let num_channels_raw = r.u16()?;
    let num_patterns_raw = r.u16()?;
    let num_instruments_raw = r.u16()?;
    let flags = r.u16()?;
    let speed = r.u16()?;
    let bpm = r.u16()?;

    if num_channels_raw == 0 || num_channels_raw > XM_MAX_CHANNELS {
        return format_err(format!(
            "unsupported channel count {num_channels_raw} (1..{XM_MAX_CHANNELS} supported)"
        ));
    }
    let channels = num_channels_raw as usize;
    let num_patterns = (num_patterns_raw as usize).min(MAX_PATTERNS);
    let num_instruments = (num_instruments_raw as usize).min(XM_MAX_INSTRUMENTS);

    // Order table lives at fixed offset 80 and is 256 bytes long.
    let mut orders: Vec<u16> = Vec::with_capacity(256);
    if data.len() >= 336 {
        for i in 0..256 {
            orders.push(data[80 + i] as u16);
        }
    } else {
        r.seek(80);
        for _ in 0..256 {
            orders.push(r.u8().unwrap_or(0) as u16);
        }
    }
    let song_length = song_length.clamp(1, MAX_ORDERS);
    orders.truncate(song_length);

    if header_size < 20 {
        return format_err(format!("invalid XM header size {header_size}"));
    }
    let pattern_start = 60usize.saturating_add(header_size as usize);
    if pattern_start > data.len() {
        return format_err("XM header size points past end of file");
    }
    r.seek(pattern_start);

    // ---- Patterns -------------------------------------------------------
    let mut patterns: Vec<Pattern> = Vec::with_capacity(num_patterns.max(1));
    for p_idx in 0..num_patterns {
        if r.remaining() < 8 {
            patterns.push(Pattern::new(DEFAULT_ROWS, channels));
            continue;
        }
        let pat_header_len = r.u32()? as usize;
        let min_pat_header = if version < 0x0103 { 8 } else { 9 };
        if pat_header_len < min_pat_header {
            return format_err(format!(
                "pattern {p_idx} has invalid header length {pat_header_len}"
            ));
        }
        let _pack_type = r.u8()?;
        let (rows, packed_size) = if version < 0x0103 {
            let rows = r.u8()? as usize + 1;
            let packed = r.u16()? as usize;
            (rows, packed)
        } else {
            let rows = r.u16()? as usize;
            let packed = r.u16()? as usize;
            (rows, packed)
        };
        // Skip any extra pattern header bytes.
        let consumed = if version < 0x0103 { 8 } else { 9 };
        if pat_header_len > consumed {
            r.skip(pat_header_len - consumed);
        }
        let rows = if rows == 0 {
            DEFAULT_ROWS
        } else {
            rows.clamp(1, MAX_ROWS)
        };
        let packed = r.take_available(packed_size);
        let mut pattern = Pattern::new(rows, channels);
        unpack_pattern(packed, &mut pattern, channels);
        patterns.push(pattern);
    }
    // Skip any excess patterns beyond MAX_PATTERNS so instruments still line up.
    for _ in num_patterns..(num_patterns_raw as usize) {
        if r.remaining() < 8 {
            break;
        }
        let pat_header_len = r.u32()? as usize;
        let min_pat_header = if version < 0x0103 { 8 } else { 9 };
        if pat_header_len < min_pat_header {
            break;
        }
        let _pack_type = r.u8()?;
        let packed_size = if version < 0x0103 {
            let _rows = r.u8()?;
            r.u16()? as usize
        } else {
            let _rows = r.u16()?;
            r.u16()? as usize
        };
        let consumed = if version < 0x0103 { 8 } else { 9 };
        if pat_header_len > consumed {
            r.skip(pat_header_len - consumed);
        }
        r.skip(packed_size);
    }
    if patterns.is_empty() {
        patterns.push(Pattern::new(DEFAULT_ROWS, channels));
    }

    // ---- Instruments ----------------------------------------------------
    let mut instruments: Vec<Instrument> = Vec::with_capacity(XM_MAX_INSTRUMENTS);
    for ins_idx in 0..num_instruments {
        if r.remaining() < 4 {
            break;
        }
        let start = r.pos;
        let raw_size = r.u32()?;
        if raw_size == 0 {
            instruments.push(Instrument::default());
            continue;
        }
        let header_size = raw_size as usize;
        if header_size < 4 {
            return format_err(format!(
                "instrument {} has invalid header size {header_size}",
                ins_idx + 1
            ));
        }
        let total_avail = r.remaining() + 4;
        let avail = header_size.min(total_avail);
        let hdr = &data[start..start + avail];
        r.seek(start + avail);

        if header_size < 29 || hdr.len() < 29 {
            instruments.push(Instrument::default());
            continue;
        }

        let mut ins = Instrument::default();
        ins.name = decode_name(&hdr[4..26.min(hdr.len())]);
        let num_samples = read_u16(hdr, 27) as usize;
        let sample_header_size = if hdr.len() >= 33 {
            let v = read_u32(hdr, 29) as usize;
            if v < 40 {
                40
            } else {
                v
            }
        } else {
            40
        };

        // Sample map (96 bytes at offset 33).
        if hdr.len() >= 129 {
            ins.sample_map.copy_from_slice(&hdr[33..129]);
        }

        // Envelopes, vibrato, fadeout (offsets follow the 263-byte FT2 header).
        if hdr.len() >= 241 {
            ins.vol_env = parse_envelope(
                &hdr[129..177],
                hdr[225],
                hdr[227],
                hdr[228],
                hdr[229],
                hdr[233],
            );
            ins.pan_env = parse_envelope(
                &hdr[177..225],
                hdr[226],
                hdr[230],
                hdr[231],
                hdr[232],
                hdr[234],
            );
            ins.vibrato = Vibrato {
                kind: hdr[235] & 3,
                sweep: hdr[236],
                depth: hdr[237],
                rate: hdr[238],
            };
            ins.fadeout = read_u16(hdr, 239).min(0x0FFF);
        }

        // Sample headers are read relative to the true end of the declared header.
        let mut sample_metas: Vec<SampleMeta> = Vec::new();
        if header_size >= 33 && hdr.len() >= 33 {
            // Sample headers are read relative to the true end of the declared header.
            r.seek(start.saturating_add(header_size).min(data.len()));
            let count = num_samples.min(64);
            let sample_header_size = sample_header_size.max(40);
            for _ in 0..count {
                if r.remaining() < 40 {
                    break;
                }
                let sh = r.take(40)?;
                let raw_len = read_u32(sh, 0) as usize;
                let raw_loop_start = read_u32(sh, 4) as usize;
                let raw_loop_len = read_u32(sh, 8) as usize;
                let vol = sh[12].min(64);
                let finetune = sh[13] as i8;
                let sflags = sh[14];
                let pan = sh[15];
                let rel_note = sh[16] as i8;
                let reserved = sh[17];
                let sname = decode_name(&sh[18..40]);
                let sixteen = sflags & 0x10 != 0;
                let stereo = sflags & 0x20 != 0;
                let compressed = reserved == 0xAD;
                let frame_div = if sixteen { 2 } else { 1 };
                let stored_bytes = raw_len.min(XM_MAX_SAMPLE_BYTES);
                let skip_after = raw_len.saturating_sub(stored_bytes);
                if sample_header_size > 40 {
                    r.skip(sample_header_size - 40);
                }
                sample_metas.push(SampleMeta {
                    name: sname,
                    stored_bytes,
                    skip_after,
                    loop_start: raw_loop_start / frame_div,
                    loop_len: raw_loop_len / frame_div,
                    volume: vol,
                    finetune,
                    flags: sflags,
                    panning: pan,
                    rel_note,
                    sixteen,
                    stereo,
                    compressed,
                });
                let _ = raw_loop_len;
            }
            if num_samples > count {
                r.skip((num_samples - count).saturating_mul(sample_header_size));
            }

            // Sample data blocks follow all sample headers of this instrument.
            let mut retained: Vec<Sample> = Vec::new();
            for (j, meta) in sample_metas.iter().enumerate() {
                let bytes = if meta.compressed {
                    // ModPlug's ADPCM samples are outside the XM specification;
                    // advance past the block instead of decoding garbage.
                    r.skip(meta.stored_bytes);
                    notes.push(format!(
                        "Instrument {:02X} sample {}: ModPlug ADPCM compression is not supported; sample '{}' left empty",
                        ins_idx + 1,
                        j + 1,
                        meta.name
                    ));
                    &[][..]
                } else {
                    r.take_available(meta.stored_bytes)
                };
                if meta.skip_after > 0 {
                    r.skip(meta.skip_after);
                }
                if j >= MAX_SAMPLES_PER_INSTRUMENT {
                    if j == MAX_SAMPLES_PER_INSTRUMENT {
                        notes.push(format!(
                            "Instrument {:02X}: {} samples; only the first {} are kept",
                            ins_idx + 1,
                            sample_metas.len(),
                            MAX_SAMPLES_PER_INSTRUMENT
                        ));
                    }
                    continue;
                }
                let mut sample = Sample {
                    name: meta.name.clone(),
                    data: Pcm::default(),
                    volume: meta.volume,
                    finetune: meta.finetune,
                    panning: meta.panning,
                    rel_note: meta.rel_note,
                    loop_start: 0,
                    loop_length: 0,
                    loop_type: LoopType::None,
                    bits: if meta.sixteen { 16 } else { 8 },
                    generator: None,
                };
                let frame_bytes = if meta.sixteen { 2 } else { 1 };
                // Stereo samples (written by ModPlug/OpenMPT, not FT2) store
                // non-interleaved channels: all left frames delta-encoded,
                // followed by all right frames delta-encoded separately.
                let channels = if meta.stereo { 2 } else { 1 };
                if !meta.compressed {
                    let (data, frames) = if meta.stereo {
                        let pair_bytes = frame_bytes * 2;
                        let usable = (bytes.len() / pair_bytes) * pair_bytes;
                        let half = usable / 2;
                        let left = decode_sample_data(&bytes[..half], meta.sixteen);
                        let right = decode_sample_data(&bytes[half..usable], meta.sixteen);
                        notes.push(format!(
                            "Instrument {:02X} sample '{}': stereo sample kept as stereo",
                            ins_idx + 1,
                            meta.name
                        ));
                        let interleaved = interleave_stereo(&left, &right);
                        let frames = interleaved.len() / 2;
                        (Pcm::from_interleaved_stereo(interleaved), frames)
                    } else {
                        let mono = decode_sample_data(bytes, meta.sixteen);
                        let frames = mono.len();
                        (Pcm::from_vec(mono), frames)
                    };
                    sample.data = data;
                    let has_loop = meta.flags & 0x03 != 0;
                    if has_loop && frames > 0 {
                        let ping = meta.flags & 0x02 != 0;
                        let ls = (meta.loop_start / channels).min(frames);
                        let mut ll = (meta.loop_len / channels).min(frames.saturating_sub(ls));
                        if ll >= 2 {
                            sample.loop_start = ls as u32;
                            sample.loop_length = ll as u32;
                            sample.loop_type = if ping {
                                LoopType::PingPong
                            } else {
                                LoopType::Forward
                            };
                        } else {
                            ll = 0;
                            let _ = ll;
                        }
                    }
                }
                retained.push(sample);
            }
            ins.samples = retained;
        } else {
            ins.samples.clear();
        }

        // Validate map entries: FT2 clears entries pointing at missing samples.
        for m in ins.sample_map.iter_mut() {
            if *m as usize >= ins.samples.len() {
                *m = 0;
            }
        }
        instruments.push(ins);
    }

    let mut module = Module {
        name,
        tracker,
        version,
        orders,
        restart_pos,
        channels,
        patterns,
        instruments,
        flags,
        playback_profile: PlaybackProfile::Xm,
        speed,
        bpm,
        arranger: None,
        channel_groups: Vec::new(),
        instrument_groups: Vec::new(),
        grids: Vec::new(),
        master_fx: crate::model::MasterFx::default(),
        mixer: crate::model::MixerState::default(),
        channel_send_a: vec![0; channels],
        channel_send_b: vec![0; channels],
        channel_filter: vec![crate::model::DEFAULT_CHANNEL_FILTER; channels],
        channel_hpf: vec![0; channels],
        channel_drive: vec![0; channels],
        channel_eq_low: vec![0; channels],
        channel_eq_mid: vec![0; channels],
        channel_eq_high: vec![0; channels],
        channel_duck: vec![crate::model::ChannelDucking::default(); channels],
        channel_fx_order: vec![crate::model::DEFAULT_CHANNEL_FX_ORDER; channels],
        send_buses: crate::model::SendBuses::default(),
        automation: Vec::new(),
        macros: [crate::model::Macro::default(); crate::model::MAX_MACROS],
        midi_map: Vec::new(),
        scale_root: 0,
        scale: 0,
        scale_lock: false,
        custom_scales: Vec::new(),
        path: None,
        modified: false,
    };
    // Fill missing instrument slots and repair any odd values.
    module.sanitize();
    // Note: sanitize clamps speed/bpm; XM spec allows speed 1..31, BPM 32..255.
    Ok(module)
}

struct SampleMeta {
    name: String,
    stored_bytes: usize,
    skip_after: usize,
    loop_start: usize,
    loop_len: usize,
    volume: u8,
    finetune: i8,
    flags: u8,
    panning: u8,
    rel_note: i8,
    sixteen: bool,
    stereo: bool,
    compressed: bool,
}

fn parse_envelope(
    raw: &[u8],
    num_points: u8,
    sustain: u8,
    loop_start: u8,
    loop_end: u8,
    flags: u8,
) -> Envelope {
    let count = (num_points as usize).min(MAX_ENVELOPE_POINTS);
    let mut points = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * 4;
        if off + 4 > raw.len() {
            break;
        }
        let x = read_u16(raw, off);
        let y = read_u16(raw, off + 2).min(64);
        points.push((x, y));
    }
    Envelope {
        points,
        curves: Vec::new(),
        sustain,
        loop_start,
        loop_end,
        flags,
    }
}

fn unpack_pattern(packed: &[u8], pattern: &mut Pattern, channels: usize) {
    let rows = pattern.rows;
    let mut p = 0usize;
    let len = packed.len();
    'outer: for row in 0..rows {
        for ch in 0..channels {
            if p >= len {
                break 'outer;
            }
            let b = packed[p];
            p += 1;
            let mut cell = Cell::default();
            if b & 0x80 != 0 {
                if b & 0x01 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.note = packed[p];
                    p += 1;
                }
                if b & 0x02 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.instrument = packed[p] as u16;
                    p += 1;
                }
                if b & 0x04 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.volume = packed[p];
                    p += 1;
                }
                if b & 0x08 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.effect = packed[p];
                    p += 1;
                }
                if b & 0x10 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.param = packed[p];
                    p += 1;
                }
            } else {
                if p + 4 > len {
                    break 'outer;
                }
                cell.note = b;
                cell.instrument = packed[p] as u16;
                cell.volume = packed[p + 1];
                cell.effect = packed[p + 2];
                cell.param = packed[p + 3];
                p += 4;
            }
            // Normalize stray note values.
            if cell.note > NOTE_OFF {
                cell.note = 0;
            }
            if cell.instrument > XM_MAX_INSTRUMENTS as u16 {
                cell.instrument = 0;
            }
            pattern.set(row, ch, channels, cell);
        }
    }
}

pub fn load_xm(path: &Path) -> Result<Module> {
    let data = fs::read(path)?;
    let mut module = parse_xm(&data).map_err(|e| match e {
        Ft2Error::Format(s) => Ft2Error::Format(format!("{}: {}", path.display(), s)),
        other => other,
    })?;
    module.path = Some(path.to_path_buf());
    module.modified = false;
    Ok(module)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn build_xm_sample_file(
        song_name: &[u8],
        sample_flags: u8,
        reserved: u8,
        sample_name: &[u8],
        length: u32,
        loop_start: u32,
        loop_len: u32,
        data: &[u8],
    ) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(XM_SIGNATURE);
        let mut name = [b' '; 20];
        name[..song_name.len()].copy_from_slice(song_name);
        out.extend_from_slice(&name);
        out.push(XM_EOF);
        out.extend_from_slice(&[b' '; 20]);
        out.extend_from_slice(&XM_VERSION_104.to_le_bytes());
        out.extend_from_slice(&XM_HEADER_SIZE.to_le_bytes());
        for v in [1u16, 0, 1, 1, 1, 1, 6, 125] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&[0u8; 256]);
        out.extend_from_slice(&9u32.to_le_bytes());
        out.push(0);
        out.extend_from_slice(&64u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        let mut hdr = vec![0u8; XM_INSTRUMENT_HEADER_SIZE as usize];
        hdr[0..4].copy_from_slice(&XM_INSTRUMENT_HEADER_SIZE.to_le_bytes());
        const INS_NAME: &[u8] = b"\x82l\x8Ave Instrument";
        hdr[4..4 + INS_NAME.len()].copy_from_slice(INS_NAME);
        hdr[27..29].copy_from_slice(&1u16.to_le_bytes());
        hdr[29..33].copy_from_slice(&XM_SAMPLE_HEADER_SIZE.to_le_bytes());
        out.extend_from_slice(&hdr);
        let mut sh = [0u8; 40];
        sh[0..4].copy_from_slice(&length.to_le_bytes());
        sh[4..8].copy_from_slice(&loop_start.to_le_bytes());
        sh[8..12].copy_from_slice(&loop_len.to_le_bytes());
        sh[12] = 64;
        sh[14] = sample_flags;
        sh[15] = 128;
        sh[17] = reserved;
        sh[18..18 + sample_name.len()].copy_from_slice(sample_name);
        out.extend_from_slice(&sh);
        out.extend_from_slice(data);
        for _ in 1..XM_MAX_INSTRUMENTS {
            out.extend_from_slice(&29u32.to_le_bytes());
            out.extend_from_slice(&[0u8; 25]);
        }
        out
    }

    /// Delta-encode 16-bit PCM values the way XM stores sample data.
    fn delta16(values: &[i16]) -> Vec<u8> {
        let mut out = Vec::with_capacity(values.len() * 2);
        let mut prev = 0i16;
        for &v in values {
            out.extend_from_slice(&v.wrapping_sub(prev).to_le_bytes());
            prev = v;
        }
        out
    }

    #[test]
    fn adpcm_samples_are_reported_instead_of_decoding_garbage() {
        let bytes = build_xm_sample_file(b"adpcm", 0x10, 0xAD, b"packed", 64, 0, 0, &[0x55; 64]);
        let (m, notes) = parse_xm_with_notes(&bytes).unwrap();
        let smp = &m.instruments[0].samples[0];
        assert!(smp.data.is_empty());
        assert_eq!(smp.name, "packed");
        assert_eq!(
            m.instruments[1].name, "",
            "later instruments must still line up"
        );
        assert_eq!(m.patterns[0].rows, 64);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("ADPCM"), "{notes:?}");
        // The sample name is preserved for a later manual replacement.
        assert!(notes[0].contains("'packed'"), "{notes:?}");
    }

    #[test]
    fn xm_samples_longer_than_export_limit_import_untruncated() {
        let frames = EXPORT_MAX_SAMPLE_FRAMES + 10;
        let values = vec![0i16; frames];
        let data = delta16(&values);
        let bytes = build_xm_sample_file(b"long", 0x10, 0, b"long", data.len() as u32, 0, 0, &data);
        let (m, notes) = parse_xm_with_notes(&bytes).unwrap();
        assert_eq!(m.instruments[0].samples[0].data.frames(), frames);
        assert!(notes.is_empty(), "{notes:?}");
    }
}
