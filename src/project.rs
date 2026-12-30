//! Native LoomTrak Studio project container (`.ltstudio`).
//!
//! A project embeds a standard XM image (all patterns, samples and instruments)
//! plus non-destructive metadata that XM/MOD cannot store: the Song Arranger
//! lane matrix, Pattern editor channel groups (trailing `GRPS` chunk),
//! sidebar instrument groups (trailing `IGRP` chunk), GRID step devices
//! (trailing `GRDS` chunk), instrument-level ChipTune/SID patches
//! (trailing `SIDI` chunk), per-cell exact SID import automation (trailing
//! `SIDA`, `SIDM` and `SIDR` chunks for frequency/pulse, modulator and
//! ADSR/control automation), Sound Lab generator recipes for generated
//! samples including layer-format SID voices (trailing `SNDG` chunk), the
//! Master FX bus (`MFX1`), routing/send buses/automation/macros/MIDI learn
//! (`MIXR`), per-song mixer/limiter state (`MIXS`), lossless PCM & loop metadata
//! for stereo, long, and float/non-XM-exact samples (`STRS`), the playback
//! compatibility profile (`PROF`),
//! full UTF-8 song/tracker/instrument/sample names (`NAME`), unclamped
//! instrument fadeouts (`FADE`), and metadata for sample-less instruments
//! (`INSM`). The embedded XM carries a standard/fallback copy.
//! Baked XM multisamples stay in the embedded XM image for export and fallback
//! playback. Files remain self-contained.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{format_err, Result};
use crate::model::*;
use crate::xm;

/// File extension used for LoomTrak Studio projects.
pub const PROJECT_EXT: &str = "ltstudio";

const MAGIC: &[u8; 16] = b"LOOMTRAK-STUDIO\0";
const VERSION: u32 = 2;

static TMP_FILE_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Returns `true` when `path` uses `.ltstudio` (LoomTrak Studio).
pub fn is_project_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(PROJECT_EXT))
}

/// Returns `true` when `name` ends with `.ltstudio` (case-insensitive).
pub fn is_project_filename(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".ltstudio")
}

pub fn is_project_data(data: &[u8]) -> bool {
    data.len() >= MAGIC.len() && &data[..MAGIC.len()] == MAGIC
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

const MAX_EXACT_NAME_BYTES: usize = 4096;

fn name_prefix(name: &str) -> &[u8] {
    let mut end = name.len().min(MAX_EXACT_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name.as_bytes()[..end]
}

fn needs_exact_name(s: &str, xm_limit: usize) -> bool {
    s.len() > xm_limit
        || !s.is_ascii()
        || s.bytes().any(|b| b < 0x20 || b == 0x7F)
        || s.ends_with(' ')
}

fn sample_needs_exact_pcm(smp: &Sample) -> bool {
    if smp.data.is_stereo() || smp.data.frames() > crate::model::EXPORT_MAX_SAMPLE_FRAMES {
        return true;
    }
    let raw = smp.data.raw();
    if smp.bits == 8 {
        raw.iter().any(|&f| {
            let q = (f * 128.0).round().clamp(-128.0, 127.0) as i8 as f32 / 128.0;
            q != f
        })
    } else {
        raw.iter().any(|&f| {
            let q = (f * 32768.0).round().clamp(-32768.0, 32767.0) as i16 as f32 / 32768.0;
            q != f
        })
    }
}

fn empty_ins_has_meta(ins: &Instrument) -> bool {
    ins.samples.is_empty()
        && (ins.vol_env != Envelope::default()
            || ins.pan_env != Envelope::default()
            || ins.vibrato != Vibrato::default())
}

fn write_envelope_chunk(out: &mut Vec<u8>, env: &Envelope) {
    let count = env.points.len().min(MAX_ENVELOPE_POINTS);
    out.push(count as u8);
    for &(tick, val) in env.points.iter().take(count) {
        out.extend_from_slice(&tick.to_le_bytes());
        out.extend_from_slice(&val.to_le_bytes());
    }
    out.push(env.sustain);
    out.push(env.loop_start);
    out.push(env.loop_end);
    out.push(env.flags);
}

fn read_envelope_chunk(data: &[u8], pos: &mut usize) -> Result<Envelope> {
    if *pos >= data.len() {
        return format_err("truncated LoomTrak Studio project envelope");
    }
    let count = data[*pos] as usize;
    *pos += 1;
    if count > MAX_ENVELOPE_POINTS {
        return format_err("LoomTrak Studio project envelope point count exceeds limit");
    }
    let needed = count * 4 + 4;
    if pos.checked_add(needed).is_none_or(|e| e > data.len()) {
        return format_err("truncated LoomTrak Studio project envelope body");
    }
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        let tick = u16::from_le_bytes([data[*pos], data[*pos + 1]]);
        let val = u16::from_le_bytes([data[*pos + 2], data[*pos + 3]]);
        *pos += 4;
        points.push((tick, val));
    }
    let sustain = data[*pos];
    let loop_start = data[*pos + 1];
    let loop_end = data[*pos + 2];
    let flags = data[*pos + 3];
    *pos += 4;
    Ok(Envelope {
        points,
        sustain,
        loop_start,
        loop_end,
        flags,
    })
}

fn read_utf8_name(data: &[u8], pos: &mut usize, label: &str) -> Result<String> {
    let len = read_u32(data, pos)? as usize;
    if len > MAX_EXACT_NAME_BYTES || pos.checked_add(len).is_none_or(|e| e > data.len()) {
        return format_err(format!("invalid LoomTrak Studio project {label} name"));
    }
    let s = String::from_utf8(data[*pos..*pos + len].to_vec()).map_err(|_| {
        crate::error::Ft2Error::Format(format!("invalid UTF-8 in project {label} name"))
    })?;
    *pos += len;
    Ok(s)
}

fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) -> Result<()> {
    let len = u32::try_from(payload.len()).map_err(|_| {
        crate::error::Ft2Error::Format("LoomTrak Studio project chunk too large".into())
    })?;
    out.extend_from_slice(tag);
    push_u32(out, len);
    out.extend_from_slice(payload);
    Ok(())
}

fn read_u32(data: &[u8], pos: &mut usize) -> Result<u32> {
    let end = pos
        .checked_add(4)
        .filter(|&e| e <= data.len())
        .ok_or_else(|| {
            crate::error::Ft2Error::Format("truncated LoomTrak Studio project".into())
        })?;
    let v = u32::from_le_bytes(data[*pos..end].try_into().unwrap());
    *pos = end;
    Ok(v)
}

fn read_u16(data: &[u8], pos: &mut usize) -> Result<u16> {
    let end = pos
        .checked_add(2)
        .filter(|&e| e <= data.len())
        .ok_or_else(|| {
            crate::error::Ft2Error::Format("truncated LoomTrak Studio project".into())
        })?;
    let v = u16::from_le_bytes(data[*pos..end].try_into().unwrap());
    *pos = end;
    Ok(v)
}

pub fn encode_project(module: &Module) -> Result<Vec<u8>> {
    // The embedded XM has a 16-bit packed pattern size. Store oversized
    // patterns in a project chunk and leave matching empty placeholders in XM.
    let channels = module.channels.clamp(1, MAX_CHANNELS);
    let large_patterns: Vec<usize> = module
        .patterns
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            (xm::packed_pattern_size(p, channels) > u16::MAX as usize).then_some(i)
        })
        .collect();
    let mut xm_module;
    let xm_source = if large_patterns.is_empty() {
        module
    } else {
        xm_module = module.clone();
        for &i in &large_patterns {
            xm_module.patterns[i].cells.fill(Cell::default());
        }
        &xm_module
    };
    let xm_bytes = xm::write_xm(xm_source)?;
    let xm_len = u32::try_from(xm_bytes.len()).map_err(|_| {
        crate::error::Ft2Error::Format("LoomTrak Studio project XM image too large".into())
    })?;
    let mut out = Vec::with_capacity(64 + xm_bytes.len());
    out.extend_from_slice(MAGIC);
    push_u32(&mut out, VERSION);
    push_u32(&mut out, xm_len);
    match &module.arranger {
        Some(arr) if module.has_arranger_overrides() => {
            out.push(1);
            let slots = arr.slots.len().min(MAX_ORDERS);
            let channels = module.channels.clamp(1, MAX_CHANNELS);
            push_u32(&mut out, slots as u32);
            push_u32(&mut out, channels as u32);
            for slot in 0..slots {
                for ch in 0..channels {
                    let lane = arr
                        .slots
                        .get(slot)
                        .and_then(|l| l.get(ch))
                        .copied()
                        .unwrap_or(LaneRef::Primary);
                    match lane {
                        LaneRef::Primary => out.push(0),
                        LaneRef::Off => out.push(1),
                        LaneRef::Pattern(p) => {
                            out.push(2);
                            out.extend_from_slice(&p.to_le_bytes());
                        }
                    }
                }
            }
        }
        _ => out.push(0),
    }
    out.extend_from_slice(&xm_bytes);
    if !large_patterns.is_empty() {
        let mut chunk = Vec::new();
        push_u32(&mut chunk, large_patterns.len() as u32);
        for &i in &large_patterns {
            let pat = &module.patterns[i];
            push_u32(&mut chunk, i as u32);
            for row in 0..pat.rows {
                for ch in 0..channels {
                    let c = pat.get(row, ch, channels);
                    chunk.extend_from_slice(&[c.note, c.instrument, c.volume, c.effect, c.param]);
                }
            }
        }
        push_chunk(&mut out, b"PATS", &chunk)?;
    }
    if module.playback_profile != PlaybackProfile::Native {
        push_chunk(&mut out, b"PROF", &[module.playback_profile.to_u8()])?;
    }
    // Version 2 wraps every trailing metadata chunk as [tag:4][len:u32][payload]
    // so chunks never conflict regardless of ordering and unknown future chunks
    // can be skipped cleanly.
    if !module.channel_groups.is_empty() {
        let mut chunk = Vec::new();
        push_u32(&mut chunk, module.channel_groups.len() as u32);
        for g in &module.channel_groups {
            let name = g.name.as_bytes();
            push_u32(&mut chunk, name.len() as u32);
            chunk.extend_from_slice(name);
            push_u32(&mut chunk, g.start as u32);
            push_u32(&mut chunk, g.count as u32);
            chunk.push(u8::from(g.collapsed));
        }
        push_chunk(&mut out, b"GRPS", &chunk)?;
    }
    if !module.instrument_groups.is_empty() {
        let mut chunk = Vec::new();
        push_u32(&mut chunk, module.instrument_groups.len() as u32);
        for g in &module.instrument_groups {
            let name = g.name.as_bytes();
            push_u32(&mut chunk, name.len() as u32);
            chunk.extend_from_slice(name);
            push_u32(&mut chunk, g.start as u32);
            push_u32(&mut chunk, g.count as u32);
            chunk.push(u8::from(g.collapsed));
        }
        push_chunk(&mut out, b"IGRP", &chunk)?;
    }
    if !module.grids.is_empty() {
        let mut chunk = Vec::new();
        push_u32(&mut chunk, module.grids.len() as u32);
        for grid in &module.grids {
            let name = grid.name.as_bytes();
            push_u32(&mut chunk, name.len() as u32);
            chunk.extend_from_slice(name);
            push_u32(&mut chunk, grid.base_channel as u32);
            push_u32(&mut chunk, grid.columns.len() as u32);
            chunk.extend_from_slice(&grid.columns);
            for col in 0..grid.columns.len() {
                chunk.push(grid.root_note(col));
            }
        }
        for grid in &module.grids {
            chunk.push(grid.scale_root_pc());
            chunk.push(grid.scale_idx() as u8);
        }
        push_chunk(&mut out, b"GRDS", &chunk)?;
    }
    if module.instruments.iter().any(|ins| ins.sid.is_some()) {
        let mut chunk = Vec::new();
        let count = module
            .instruments
            .iter()
            .filter(|ins| ins.sid.is_some())
            .count() as u32;
        push_u32(&mut chunk, count);
        for (idx, ins) in module.instruments.iter().enumerate() {
            if let Some(patch) = &ins.sid {
                push_u32(&mut chunk, idx as u32);
                crate::sid::encode_patch(patch, &mut chunk);
            }
        }
        push_chunk(&mut out, b"SIDI", &chunk)?;
    }
    let sid_cells: Vec<(u32, u32, u16, u16)> = module
        .patterns
        .iter()
        .enumerate()
        .flat_map(|(pi, pat)| {
            pat.cells
                .iter()
                .enumerate()
                .filter(|(_, c)| c.sid_freq != 0 || c.sid_pw != 0)
                .map(move |(ci, c)| (pi as u32, ci as u32, c.sid_freq, c.sid_pw))
        })
        .collect();
    if !sid_cells.is_empty() {
        let mut chunk = Vec::with_capacity(4 + sid_cells.len() * 12);
        push_u32(&mut chunk, sid_cells.len() as u32);
        for (pi, ci, freq, pw) in sid_cells {
            push_u32(&mut chunk, pi);
            push_u32(&mut chunk, ci);
            chunk.extend_from_slice(&freq.to_le_bytes());
            chunk.extend_from_slice(&pw.to_le_bytes());
        }
        push_chunk(&mut out, b"SIDA", &chunk)?;
    }
    let sid_mod_cells: Vec<(u32, u32, u16)> = module
        .patterns
        .iter()
        .enumerate()
        .flat_map(|(pi, pat)| {
            pat.cells
                .iter()
                .enumerate()
                .filter(|(_, c)| c.sid_mod_freq != 0)
                .map(move |(ci, c)| (pi as u32, ci as u32, c.sid_mod_freq))
        })
        .collect();
    if !sid_mod_cells.is_empty() {
        let mut chunk = Vec::with_capacity(4 + sid_mod_cells.len() * 10);
        push_u32(&mut chunk, sid_mod_cells.len() as u32);
        for (pi, ci, freq) in sid_mod_cells {
            push_u32(&mut chunk, pi);
            push_u32(&mut chunk, ci);
            chunk.extend_from_slice(&freq.to_le_bytes());
        }
        push_chunk(&mut out, b"SIDM", &chunk)?;
    }
    // Hidden captured ADSR + waveform/control register writes with an explicit
    // presence bitmask so partial cells (e.g. only ctrl set) keep unset fields
    // at 0 instead of turning them into explicit register 0x00.
    let sid_adsr_cells: Vec<(u32, u32, u8, u8, u8, u8)> = module
        .patterns
        .iter()
        .enumerate()
        .flat_map(|(pi, pat)| {
            pat.cells
                .iter()
                .enumerate()
                .filter(|(_, c)| c.sid_ad.is_some() || c.sid_sr.is_some() || c.sid_ctrl.is_some())
                .map(move |(ci, c)| {
                    let mask = u8::from(c.sid_ad.is_some())
                        | (u8::from(c.sid_sr.is_some()) << 1)
                        | (u8::from(c.sid_ctrl.is_some()) << 2);
                    (
                        pi as u32,
                        ci as u32,
                        mask,
                        c.sid_ad.unwrap_or(0),
                        c.sid_sr.unwrap_or(0),
                        c.sid_ctrl.unwrap_or(0),
                    )
                })
        })
        .collect();
    if !sid_adsr_cells.is_empty() {
        let mut chunk = Vec::with_capacity(4 + sid_adsr_cells.len() * 12);
        push_u32(&mut chunk, sid_adsr_cells.len() as u32);
        for (pi, ci, mask, ad, sr, ctrl) in sid_adsr_cells {
            push_u32(&mut chunk, pi);
            push_u32(&mut chunk, ci);
            chunk.push(mask);
            chunk.push(ad);
            chunk.push(sr);
            chunk.push(ctrl);
        }
        push_chunk(&mut out, b"SIDR", &chunk)?;
    }
    let recipes: Vec<(u32, u32, &crate::synth::SoundParams)> = module
        .instruments
        .iter()
        .enumerate()
        .flat_map(|(ii, ins)| {
            ins.samples.iter().enumerate().filter_map(move |(si, smp)| {
                smp.generator.as_deref().map(|p| (ii as u32, si as u32, p))
            })
        })
        .collect();
    if !recipes.is_empty() {
        let mut chunk = Vec::new();
        push_u32(&mut chunk, recipes.len() as u32);
        for (ii, si, params) in recipes {
            push_u32(&mut chunk, ii);
            push_u32(&mut chunk, si);
            crate::synth::encode_sound_params(params, &mut chunk);
        }
        push_chunk(&mut out, b"SNDG", &chunk)?;
    }
    // Exact PCM (f32 LE) so `.ltstudio` stays bit-exact for stereo samples,
    // samples longer than the XM export limit, float/non-XM-quantized mono
    // samples, and sub-2-frame / empty-sample loops.
    let exact_samples: Vec<(u32, u32, &Sample)> = module
        .instruments
        .iter()
        .enumerate()
        .flat_map(|(ii, ins)| {
            ins.samples.iter().enumerate().filter_map(move |(si, smp)| {
                sample_needs_exact_pcm(smp).then_some((ii as u32, si as u32, smp))
            })
        })
        .collect();
    if !exact_samples.is_empty() {
        let mut chunk = Vec::new();
        push_u32(&mut chunk, exact_samples.len() as u32);
        for &(ii, si, smp) in &exact_samples {
            let pcm = &smp.data;
            let channels = pcm.channels() as u32;
            let frames = pcm.frames();
            push_u32(&mut chunk, ii);
            push_u32(&mut chunk, si);
            push_u32(&mut chunk, channels);
            push_u32(&mut chunk, frames as u32);
            push_u32(&mut chunk, smp.loop_start);
            push_u32(&mut chunk, smp.loop_length);
            chunk.push(match smp.loop_type {
                LoopType::None => 0,
                LoopType::Forward => 1,
                LoopType::PingPong => 2,
            });
            for &v in pcm.raw() {
                chunk.extend_from_slice(&v.to_le_bytes());
            }
        }
        push_chunk(&mut out, b"STRS", &chunk)?;
    }
    if module.master_fx != MasterFx::default() {
        let mut chunk = Vec::new();
        crate::master_fx::encode_master_fx(&module.master_fx, &mut chunk);
        push_chunk(&mut out, b"MFX1", &chunk)?;
    }
    if !crate::routing::routing_is_default(module) {
        let chunk = crate::routing::encode_routing(module);
        push_chunk(&mut out, b"MIXR", &chunk)?;
    }
    if !crate::mix_state::mixer_is_default(module) {
        let chunk = crate::mix_state::encode_mixer(module);
        push_chunk(&mut out, b"MIXS", &chunk)?;
    }
    if !module.custom_scales.is_empty() {
        let mut chunk = Vec::new();
        let count = module.custom_scales.len().min(MAX_CUSTOM_SCALES);
        push_u32(&mut chunk, count as u32);
        for cs in module.custom_scales.iter().take(count) {
            let clean = cs.clone().sanitized();
            let nb = clean.name.as_bytes();
            chunk.push(nb.len().min(255) as u8);
            chunk.extend_from_slice(&nb[..nb.len().min(255)]);
            chunk.extend_from_slice(&clean.mask.to_le_bytes());
        }
        push_chunk(&mut out, b"CSCL", &chunk)?;
    }
    if module.scale_root_pc() != 0 || module.scale_idx() != 0 || module.scale_lock {
        let flags = u8::from(module.scale_lock);
        let chunk = [module.scale_root_pc(), module.scale_idx() as u8, flags];
        push_chunk(&mut out, b"SCAL", &chunk)?;
    }
    // Exact UTF-8 names for anything truncated or altered by the XM header.
    let exact_song_name = needs_exact_name(&module.name, 20);
    let exact_tracker = !module.tracker.is_empty() && needs_exact_name(&module.tracker, 20);
    let exact_ins_names: Vec<(u32, &str)> = module
        .instruments
        .iter()
        .enumerate()
        .filter(|(_, ins)| needs_exact_name(&ins.name, 22))
        .map(|(ii, ins)| (ii as u32, ins.name.as_str()))
        .collect();
    let exact_smp_names: Vec<(u32, u32, &str)> = module
        .instruments
        .iter()
        .enumerate()
        .flat_map(|(ii, ins)| {
            ins.samples.iter().enumerate().filter_map(move |(si, smp)| {
                needs_exact_name(&smp.name, 22).then_some((ii as u32, si as u32, smp.name.as_str()))
            })
        })
        .collect();
    if exact_song_name
        || exact_tracker
        || !exact_ins_names.is_empty()
        || !exact_smp_names.is_empty()
    {
        let mut chunk = Vec::new();
        let flags = u8::from(exact_song_name) | (u8::from(exact_tracker) << 1);
        chunk.push(flags);
        if exact_song_name {
            let b = name_prefix(&module.name);
            push_u32(&mut chunk, b.len() as u32);
            chunk.extend_from_slice(b);
        }
        if exact_tracker {
            let b = name_prefix(&module.tracker);
            push_u32(&mut chunk, b.len() as u32);
            chunk.extend_from_slice(b);
        }
        push_u32(&mut chunk, exact_ins_names.len() as u32);
        for (ii, name) in exact_ins_names {
            let b = name_prefix(name);
            push_u32(&mut chunk, ii);
            push_u32(&mut chunk, b.len() as u32);
            chunk.extend_from_slice(b);
        }
        push_u32(&mut chunk, exact_smp_names.len() as u32);
        for (ii, si, name) in exact_smp_names {
            let b = name_prefix(name);
            push_u32(&mut chunk, ii);
            push_u32(&mut chunk, si);
            push_u32(&mut chunk, b.len() as u32);
            chunk.extend_from_slice(b);
        }
        push_chunk(&mut out, b"NAME", &chunk)?;
    }
    // Unclamped instrument fadeouts (> XM's 0..=4095 limit, or set on a
    // sample-less instrument whose XM header omits fadeout).
    let exact_fades: Vec<(u32, u16)> = module
        .instruments
        .iter()
        .enumerate()
        .filter(|(_, ins)| ins.fadeout > 0x0FFF || (ins.samples.is_empty() && ins.fadeout != 0))
        .map(|(ii, ins)| (ii as u32, ins.fadeout))
        .collect();
    if !exact_fades.is_empty() {
        let mut chunk = Vec::with_capacity(4 + exact_fades.len() * 6);
        push_u32(&mut chunk, exact_fades.len() as u32);
        for (ii, fade) in exact_fades {
            push_u32(&mut chunk, ii);
            chunk.extend_from_slice(&fade.to_le_bytes());
        }
        push_chunk(&mut out, b"FADE", &chunk)?;
    }
    // Envelopes and vibrato for sample-less instruments (where the embedded XM
    // writes a bare 29-byte header).
    let empty_ins_meta: Vec<(u32, &Instrument)> = module
        .instruments
        .iter()
        .enumerate()
        .filter(|(_, ins)| empty_ins_has_meta(ins))
        .map(|(ii, ins)| (ii as u32, ins))
        .collect();
    if !empty_ins_meta.is_empty() {
        let mut chunk = Vec::new();
        push_u32(&mut chunk, empty_ins_meta.len() as u32);
        for (ii, ins) in empty_ins_meta {
            push_u32(&mut chunk, ii);
            write_envelope_chunk(&mut chunk, &ins.vol_env);
            write_envelope_chunk(&mut chunk, &ins.pan_env);
            chunk.push(ins.vibrato.kind);
            chunk.push(ins.vibrato.sweep);
            chunk.push(ins.vibrato.depth);
            chunk.push(ins.vibrato.rate);
        }
        push_chunk(&mut out, b"INSM", &chunk)?;
    }
    Ok(out)
}

fn read_group_records(
    data: &[u8],
    pos: &mut usize,
    max: usize,
    label: &str,
) -> Result<Vec<(String, usize, usize, bool)>> {
    let count = read_u32(data, pos)? as usize;
    if count > max {
        return format_err(format!(
            "LoomTrak Studio project {label} group count exceeds limit"
        ));
    }
    let mut groups = Vec::with_capacity(count);
    for _ in 0..count {
        let name_len = read_u32(data, pos)? as usize;
        if name_len > 256 || *pos + name_len > data.len() {
            return format_err(format!(
                "invalid LoomTrak Studio project {label} group name"
            ));
        }
        let name = String::from_utf8(data[*pos..*pos + name_len].to_vec())
            .map_err(|_| crate::error::Ft2Error::Format("invalid group name".into()))?;
        *pos += name_len;
        let start = read_u32(data, pos)? as usize;
        let count = read_u32(data, pos)? as usize;
        if *pos >= data.len() {
            return format_err(format!("truncated LoomTrak Studio project {label} groups"));
        }
        let collapsed = match data[*pos] {
            0 => false,
            1 => true,
            other => {
                return format_err(format!(
                    "invalid LoomTrak Studio project {label} group flag {other}"
                ))
            }
        };
        *pos += 1;
        groups.push((name, start, count, collapsed));
    }
    Ok(groups)
}

pub fn parse_project(data: &[u8]) -> Result<Module> {
    if !is_project_data(data) {
        return format_err("not a LoomTrak Studio project file");
    }
    let mut pos = MAGIC.len();
    let version = read_u32(data, &mut pos)?;
    if version != VERSION {
        return format_err(format!(
            "unsupported LoomTrak Studio project version {version} (expected {VERSION})"
        ));
    }
    let xm_len = read_u32(data, &mut pos)? as usize;
    if pos >= data.len() {
        return format_err("truncated LoomTrak Studio project metadata");
    }
    let arranger_present = data[pos];
    if arranger_present > 1 {
        return format_err(format!(
            "invalid LoomTrak Studio project arranger flag {arranger_present}"
        ));
    }
    pos += 1;
    let mut arranger: Option<Arranger> = None;
    if arranger_present != 0 {
        let slots = read_u32(data, &mut pos)? as usize;
        let channels = read_u32(data, &mut pos)? as usize;
        if slots > MAX_ORDERS || channels > MAX_CHANNELS {
            return format_err("LoomTrak Studio project arranger exceeds tracker limits");
        }
        let mut lanes = Vec::with_capacity(slots);
        for _ in 0..slots {
            let mut row = Vec::with_capacity(channels);
            for _ in 0..channels {
                if pos >= data.len() {
                    return format_err("truncated LoomTrak Studio project arranger lanes");
                }
                let tag = data[pos];
                pos += 1;
                let lane = match tag {
                    0 => LaneRef::Primary,
                    1 => LaneRef::Off,
                    2 => LaneRef::Pattern(read_u16(data, &mut pos)?),
                    _ => return format_err(format!("invalid arranger lane tag {tag}")),
                };
                row.push(lane);
            }
            lanes.push(row);
        }
        arranger = Some(Arranger { slots: lanes });
    }
    let xm_end = pos
        .checked_add(xm_len)
        .filter(|&e| e <= data.len())
        .ok_or_else(|| {
            crate::error::Ft2Error::Format("truncated LoomTrak Studio project module data".into())
        })?;
    let mut module = xm::parse_xm(&data[pos..xm_end])?;
    module.arranger = arranger;
    // `.ltstudio` files default to LoomTrak-native playback semantics; the
    // embedded XM is only the interchange/fallback image. A PROF chunk, when
    // present, preserves the imported file's original profile.
    module.playback_profile = PlaybackProfile::Native;
    pos = xm_end;
    let mut saw_grps = false;
    let mut saw_igrp = false;
    let mut saw_grds = false;
    let mut saw_sidi = false;
    let mut saw_sida = false;
    let mut saw_sidm = false;
    let mut saw_sidr = false;
    let mut saw_sndg = false;
    let mut saw_cscl = false;
    let mut saw_scal = false;
    let mut saw_strs = false;
    let mut saw_mixr = false;
    let mut saw_mixs = false;
    let mut saw_name = false;
    let mut saw_fade = false;
    let mut saw_insm = false;
    let mut saw_pats = false;
    let mut saw_prof = false;
    while pos < data.len() {
        if pos.checked_add(4).is_none_or(|e| e > data.len()) {
            return format_err("unexpected trailing bytes in LoomTrak Studio project");
        }
        let tag = &data[pos..pos + 4];
        pos += 4;
        let chunk_len = read_u32(data, &mut pos)? as usize;
        let chunk_end = pos
            .checked_add(chunk_len)
            .filter(|&e| e <= data.len())
            .ok_or_else(|| {
                crate::error::Ft2Error::Format("truncated LoomTrak Studio project chunk".into())
            })?;
        let chunk_data = &data[..chunk_end];
        let mut cpos = pos;
        if tag == b"PROF" && !saw_prof {
            if cpos >= chunk_end {
                return format_err("truncated LoomTrak Studio project PROF");
            }
            let Some(profile) = PlaybackProfile::from_u8(chunk_data[cpos]) else {
                return format_err("invalid LoomTrak Studio project playback profile");
            };
            cpos += 1;
            module.playback_profile = profile;
            saw_prof = true;
        } else if tag == b"PATS" && !saw_pats {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > module.patterns.len() {
                return format_err("LoomTrak Studio project PATS count exceeds pattern count");
            }
            let channels = module.channels;
            let mut seen = vec![false; module.patterns.len()];
            for _ in 0..count {
                let idx = read_u32(chunk_data, &mut cpos)? as usize;
                let Some(pat) = module.patterns.get_mut(idx) else {
                    return format_err("invalid LoomTrak Studio project PATS index");
                };
                if seen[idx] {
                    return format_err("duplicate LoomTrak Studio project PATS index");
                }
                seen[idx] = true;
                for row in 0..pat.rows {
                    for ch in 0..channels {
                        if cpos.checked_add(5).is_none_or(|end| end > chunk_end) {
                            return format_err("truncated LoomTrak Studio project PATS");
                        }
                        let c = Cell {
                            note: chunk_data[cpos],
                            instrument: chunk_data[cpos + 1],
                            volume: chunk_data[cpos + 2],
                            effect: chunk_data[cpos + 3],
                            param: chunk_data[cpos + 4],
                            ..Cell::default()
                        };
                        cpos += 5;
                        pat.set(row, ch, channels, c);
                    }
                }
            }
            saw_pats = true;
        } else if tag == b"GRPS" && !saw_grps {
            let groups = read_group_records(chunk_data, &mut cpos, MAX_CHANNEL_GROUPS, "channel")?;
            module.channel_groups = groups
                .into_iter()
                .map(|(name, start, count, collapsed)| ChannelGroup {
                    name,
                    start,
                    count,
                    collapsed,
                })
                .collect();
            saw_grps = true;
        } else if tag == b"IGRP" && !saw_igrp {
            let groups =
                read_group_records(chunk_data, &mut cpos, MAX_INSTRUMENT_GROUPS, "instrument")?;
            module.instrument_groups = groups
                .into_iter()
                .map(|(name, start, count, collapsed)| InstrumentGroup {
                    name,
                    start,
                    count,
                    collapsed,
                })
                .collect();
            saw_igrp = true;
        } else if tag == b"GRDS" && !saw_grds {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count == 0 || count > MAX_CHANNELS {
                return format_err("invalid LoomTrak Studio project GRID count");
            }
            let mut grids = Vec::with_capacity(count);
            for _ in 0..count {
                let name_len = read_u32(chunk_data, &mut cpos)? as usize;
                if name_len > 256
                    || cpos
                        .checked_add(name_len)
                        .is_none_or(|e| e > chunk_data.len())
                {
                    return format_err("invalid LoomTrak Studio project GRID name");
                }
                let name = String::from_utf8(chunk_data[cpos..cpos + name_len].to_vec())
                    .map_err(|_| crate::error::Ft2Error::Format("invalid GRID name".into()))?;
                cpos += name_len;
                let base_channel = read_u32(chunk_data, &mut cpos)? as usize;
                let column_count = read_u32(chunk_data, &mut cpos)? as usize;
                if base_channel >= MAX_CHANNELS
                    || column_count == 0
                    || column_count > MAX_CHANNELS
                    || base_channel + column_count > MAX_CHANNELS
                {
                    return format_err("invalid LoomTrak Studio project GRID channels");
                }
                if cpos
                    .checked_add(column_count)
                    .is_none_or(|e| e > chunk_data.len())
                {
                    return format_err("truncated LoomTrak Studio project GRID columns");
                }
                let mut columns = Vec::with_capacity(column_count);
                for _ in 0..column_count {
                    let ins = chunk_data[cpos];
                    cpos += 1;
                    if ins == 0 || ins as usize > MAX_INSTRUMENTS {
                        return format_err("invalid LoomTrak Studio project GRID instrument");
                    }
                    columns.push(ins);
                }
                if cpos
                    .checked_add(column_count)
                    .is_none_or(|e| e > chunk_data.len())
                {
                    return format_err("truncated LoomTrak Studio project GRID notes");
                }
                let mut notes = Vec::with_capacity(column_count);
                for _ in 0..column_count {
                    let n = chunk_data[cpos];
                    cpos += 1;
                    if !(1..=96).contains(&n) {
                        return format_err("invalid LoomTrak Studio project GRID note");
                    }
                    notes.push(n);
                }
                grids.push(GridDevice {
                    name,
                    base_channel,
                    columns,
                    notes,
                    scale_root: 0,
                    scale: 0,
                });
            }
            if chunk_data.len() - cpos < count * 2 {
                return format_err("truncated LoomTrak Studio project GRID scales");
            }
            for grid in &mut grids {
                let root = chunk_data[cpos];
                let scale = chunk_data[cpos + 1];
                cpos += 2;
                if root >= 12 || scale as usize >= JAM_SCALES.len() + MAX_CUSTOM_SCALES {
                    return format_err("invalid LoomTrak Studio project GRID scale");
                }
                grid.scale_root = root;
                grid.scale = scale;
            }
            module.grids = grids;
            saw_grds = true;
        } else if tag == b"SIDI" && !saw_sidi {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > MAX_INSTRUMENTS {
                return format_err("LoomTrak Studio project SID patch count exceeds limit");
            }
            for _ in 0..count {
                let idx = read_u32(chunk_data, &mut cpos)? as usize;
                if idx >= MAX_INSTRUMENTS {
                    return format_err("invalid LoomTrak Studio project SID instrument index");
                }
                let patch = crate::sid::decode_patch(chunk_data, &mut cpos)?;
                if let Some(ins) = module.instruments.get_mut(idx) {
                    ins.sid = Some(patch);
                }
            }
            saw_sidi = true;
        } else if tag == b"SIDA" && !saw_sida {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > 8_000_000
                || cpos
                    .checked_add(count.saturating_mul(12))
                    .is_none_or(|e| e > chunk_data.len())
            {
                return format_err("invalid LoomTrak Studio project SID cell automation count");
            }
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let pi = read_u32(chunk_data, &mut cpos)? as usize;
                let ci = read_u32(chunk_data, &mut cpos)? as usize;
                let freq = read_u16(chunk_data, &mut cpos)?;
                let pw = read_u16(chunk_data, &mut cpos)?;
                let valid = module.patterns.get(pi).is_some_and(|p| ci < p.cells.len());
                if !valid {
                    return format_err("invalid LoomTrak Studio project SID cell automation index");
                }
                entries.push((pi, ci, freq, pw));
            }
            for (pi, ci, freq, pw) in entries {
                if let Some(cell) = module.patterns[pi].cells.get_mut(ci) {
                    cell.sid_freq = freq;
                    cell.sid_pw = pw.min(0x0FFF);
                }
            }
            saw_sida = true;
        } else if tag == b"SIDM" && !saw_sidm {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > 8_000_000
                || cpos
                    .checked_add(count.saturating_mul(10))
                    .is_none_or(|e| e > chunk_data.len())
            {
                return format_err(
                    "invalid LoomTrak Studio project SID modulator automation count",
                );
            }
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let pi = read_u32(chunk_data, &mut cpos)? as usize;
                let ci = read_u32(chunk_data, &mut cpos)? as usize;
                let freq = read_u16(chunk_data, &mut cpos)?;
                let valid = module.patterns.get(pi).is_some_and(|p| ci < p.cells.len());
                if !valid {
                    return format_err(
                        "invalid LoomTrak Studio project SID modulator automation index",
                    );
                }
                entries.push((pi, ci, freq));
            }
            for (pi, ci, freq) in entries {
                if let Some(cell) = module.patterns[pi].cells.get_mut(ci) {
                    cell.sid_mod_freq = freq;
                }
            }
            saw_sidm = true;
        } else if tag == b"SIDR" && !saw_sidr {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > 8_000_000
                || cpos
                    .checked_add(count.saturating_mul(12))
                    .is_none_or(|e| e > chunk_data.len())
            {
                return format_err("invalid LoomTrak Studio project SID register automation count");
            }
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let pi = read_u32(chunk_data, &mut cpos)? as usize;
                let ci = read_u32(chunk_data, &mut cpos)? as usize;
                let mask = chunk_data[cpos];
                cpos += 1;
                let ad = chunk_data[cpos];
                let sr = chunk_data[cpos + 1];
                let ctrl = chunk_data[cpos + 2];
                cpos += 3;
                let valid = module.patterns.get(pi).is_some_and(|p| ci < p.cells.len());
                if !valid {
                    return format_err(
                        "invalid LoomTrak Studio project SID register automation index",
                    );
                }
                entries.push((pi, ci, mask, ad, sr, ctrl));
            }
            for (pi, ci, mask, ad, sr, ctrl) in entries {
                if let Some(cell) = module.patterns[pi].cells.get_mut(ci) {
                    cell.sid_ad = (mask & 1 != 0).then_some(ad);
                    cell.sid_sr = (mask & 2 != 0).then_some(sr);
                    cell.sid_ctrl = (mask & 4 != 0).then_some(ctrl);
                }
            }
            saw_sidr = true;
        } else if tag == b"SNDG" && !saw_sndg {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > MAX_INSTRUMENTS * MAX_SAMPLES_PER_INSTRUMENT {
                return format_err("LoomTrak Studio project sample recipe count exceeds limit");
            }
            for _ in 0..count {
                let ii = read_u32(chunk_data, &mut cpos)? as usize;
                let si = read_u32(chunk_data, &mut cpos)? as usize;
                let params = crate::synth::decode_sound_params(chunk_data, &mut cpos)?;
                let Some(smp) = module
                    .instruments
                    .get_mut(ii)
                    .and_then(|ins| ins.samples.get_mut(si))
                else {
                    return format_err("invalid LoomTrak Studio project sample recipe index");
                };
                smp.generator = Some(Box::new(params));
            }
            saw_sndg = true;
        } else if tag == b"STRS" && !saw_strs {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > MAX_INSTRUMENTS * MAX_SAMPLES_PER_INSTRUMENT {
                return format_err("LoomTrak Studio project exact sample count exceeds limit");
            }
            for _ in 0..count {
                let ii = read_u32(chunk_data, &mut cpos)? as usize;
                let si = read_u32(chunk_data, &mut cpos)? as usize;
                let channels = read_u32(chunk_data, &mut cpos)? as usize;
                if !matches!(channels, 1 | 2) {
                    return format_err(
                        "invalid LoomTrak Studio project exact sample channel count",
                    );
                }
                let frames = read_u32(chunk_data, &mut cpos)? as usize;
                let loop_start = read_u32(chunk_data, &mut cpos)?;
                let loop_length = read_u32(chunk_data, &mut cpos)?;
                if cpos >= chunk_data.len() {
                    return format_err("truncated LoomTrak Studio project exact sample loop type");
                }
                let loop_type = match chunk_data[cpos] {
                    0 => LoopType::None,
                    1 => LoopType::Forward,
                    2 => LoopType::PingPong,
                    _ => return format_err("invalid LoomTrak Studio project sample loop type"),
                };
                cpos += 1;
                let floats = frames.checked_mul(channels).ok_or_else(|| {
                    crate::error::Ft2Error::Format("project sample overflow".into())
                })?;
                let bytes = floats.checked_mul(4).ok_or_else(|| {
                    crate::error::Ft2Error::Format("project sample overflow".into())
                })?;
                if cpos.checked_add(bytes).is_none_or(|e| e > chunk_data.len()) {
                    return format_err("truncated LoomTrak Studio project exact sample data");
                }
                let mut pcm = Vec::with_capacity(floats);
                for _ in 0..floats {
                    let v = f32::from_le_bytes([
                        chunk_data[cpos],
                        chunk_data[cpos + 1],
                        chunk_data[cpos + 2],
                        chunk_data[cpos + 3],
                    ]);
                    cpos += 4;
                    pcm.push(v);
                }
                let Some(smp) = module
                    .instruments
                    .get_mut(ii)
                    .and_then(|ins| ins.samples.get_mut(si))
                else {
                    return format_err("invalid LoomTrak Studio project exact sample index");
                };
                smp.data = if channels == 2 {
                    Pcm::from_interleaved_stereo(pcm)
                } else {
                    Pcm::from_vec(pcm)
                };
                smp.loop_start = loop_start;
                smp.loop_length = loop_length;
                smp.loop_type = loop_type;
            }
            saw_strs = true;
        } else if tag == b"MFX1" {
            module.master_fx = crate::master_fx::decode_master_fx(chunk_data, &mut cpos)?;
        } else if tag == b"MIXR" && !saw_mixr {
            crate::routing::decode_routing(&chunk_data[cpos..chunk_end], &mut module)?;
            cpos = chunk_end;
            saw_mixr = true;
        } else if tag == b"MIXS" && !saw_mixs {
            crate::mix_state::decode_mixer(&chunk_data[cpos..chunk_end], &mut module)?;
            cpos = chunk_end;
            saw_mixs = true;
        } else if tag == b"CSCL" && !saw_cscl {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > MAX_CUSTOM_SCALES {
                return format_err("LoomTrak Studio project custom scale count exceeds limit");
            }
            let mut scales = Vec::with_capacity(count);
            for _ in 0..count {
                if cpos >= chunk_data.len() {
                    return format_err("truncated LoomTrak Studio project CSCL chunk");
                }
                let name_len = chunk_data[cpos] as usize;
                cpos += 1;
                if cpos
                    .checked_add(name_len + 2)
                    .is_none_or(|e| e > chunk_data.len())
                {
                    return format_err("truncated LoomTrak Studio project CSCL entry");
                }
                let name = String::from_utf8(chunk_data[cpos..cpos + name_len].to_vec()).map_err(
                    |_| crate::error::Ft2Error::Format("invalid custom scale name".into()),
                )?;
                cpos += name_len;
                let mask = u16::from_le_bytes([chunk_data[cpos], chunk_data[cpos + 1]]);
                cpos += 2;
                scales.push(CustomScale { name, mask }.sanitized());
            }
            module.custom_scales = scales;
            saw_cscl = true;
        } else if tag == b"SCAL" && !saw_scal {
            if chunk_data.len() - cpos < 3 {
                return format_err("truncated LoomTrak Studio project SCAL chunk");
            }
            let root = chunk_data[cpos];
            let scale = chunk_data[cpos + 1];
            let flags = chunk_data[cpos + 2];
            cpos += 3;
            if root >= 12 || scale as usize >= JAM_SCALES.len() + MAX_CUSTOM_SCALES {
                return format_err("invalid LoomTrak Studio project SCAL values");
            }
            module.scale_root = root;
            module.scale = scale;
            module.scale_lock = flags & 1 != 0;
            saw_scal = true;
        } else if tag == b"NAME" && !saw_name {
            if cpos >= chunk_data.len() {
                return format_err("truncated LoomTrak Studio project NAME chunk");
            }
            let flags = chunk_data[cpos];
            cpos += 1;
            if flags & 1 != 0 {
                module.name = read_utf8_name(chunk_data, &mut cpos, "song")?;
            }
            if flags & 2 != 0 {
                module.tracker = read_utf8_name(chunk_data, &mut cpos, "tracker")?;
            }
            let ins_count = read_u32(chunk_data, &mut cpos)? as usize;
            if ins_count > MAX_INSTRUMENTS {
                return format_err("LoomTrak Studio project NAME instrument count exceeds limit");
            }
            for _ in 0..ins_count {
                let ii = read_u32(chunk_data, &mut cpos)? as usize;
                let name = read_utf8_name(chunk_data, &mut cpos, "instrument")?;
                let Some(ins) = module.instruments.get_mut(ii) else {
                    return format_err("invalid LoomTrak Studio project NAME instrument index");
                };
                ins.name = name;
            }
            let smp_count = read_u32(chunk_data, &mut cpos)? as usize;
            if smp_count > MAX_INSTRUMENTS * MAX_SAMPLES_PER_INSTRUMENT {
                return format_err("LoomTrak Studio project NAME sample count exceeds limit");
            }
            for _ in 0..smp_count {
                let ii = read_u32(chunk_data, &mut cpos)? as usize;
                let si = read_u32(chunk_data, &mut cpos)? as usize;
                let name = read_utf8_name(chunk_data, &mut cpos, "sample")?;
                let Some(smp) = module
                    .instruments
                    .get_mut(ii)
                    .and_then(|ins| ins.samples.get_mut(si))
                else {
                    return format_err("invalid LoomTrak Studio project NAME sample index");
                };
                smp.name = name;
            }
            saw_name = true;
        } else if tag == b"FADE" && !saw_fade {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > MAX_INSTRUMENTS {
                return format_err("LoomTrak Studio project FADE count exceeds limit");
            }
            for _ in 0..count {
                let ii = read_u32(chunk_data, &mut cpos)? as usize;
                let fade = read_u16(chunk_data, &mut cpos)?;
                let Some(ins) = module.instruments.get_mut(ii) else {
                    return format_err("invalid LoomTrak Studio project FADE instrument index");
                };
                ins.fadeout = fade;
            }
            saw_fade = true;
        } else if tag == b"INSM" && !saw_insm {
            let count = read_u32(chunk_data, &mut cpos)? as usize;
            if count > MAX_INSTRUMENTS {
                return format_err("LoomTrak Studio project INSM count exceeds limit");
            }
            for _ in 0..count {
                let ii = read_u32(chunk_data, &mut cpos)? as usize;
                let vol_env = read_envelope_chunk(chunk_data, &mut cpos)?;
                let pan_env = read_envelope_chunk(chunk_data, &mut cpos)?;
                if cpos.checked_add(4).is_none_or(|e| e > chunk_data.len()) {
                    return format_err("truncated LoomTrak Studio project INSM vibrato");
                }
                let vibrato = Vibrato {
                    kind: chunk_data[cpos],
                    sweep: chunk_data[cpos + 1],
                    depth: chunk_data[cpos + 2],
                    rate: chunk_data[cpos + 3],
                };
                cpos += 4;
                let Some(ins) = module.instruments.get_mut(ii) else {
                    return format_err("invalid LoomTrak Studio project INSM instrument index");
                };
                ins.vol_env = vol_env;
                ins.pan_env = pan_env;
                ins.vibrato = vibrato;
            }
            saw_insm = true;
        } else {
            return format_err(format!(
                "unknown LoomTrak Studio project chunk '{}'",
                String::from_utf8_lossy(tag)
            ));
        }
        if cpos != chunk_end {
            return format_err("LoomTrak Studio project chunk length mismatch");
        }
        pos = chunk_end;
    }
    module.sanitize();
    Ok(module)
}

pub fn write_project(path: &Path, module: &Module) -> Result<()> {
    let bytes = encode_project(module)?;
    Ok(write_file_atomic(path, &bytes)?)
}

/// Directory where per-session autosave files live; `None` when no OS state
/// directory is available.
pub fn autosave_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA")?;
        Some(PathBuf::from(base).join("loomtrak-studio"))
    }
    #[cfg(target_os = "macos")]
    {
        let base = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(base)
                .join("Library")
                .join("Application Support")
                .join("loomtrak-studio"),
        )
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| {
                std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local").join("state"))
            })?;
        Some(base.join("loomtrak-studio"))
    }
}

/// Legacy single-file autosave path (`autosave.ltstudio`).
pub fn autosave_path() -> Option<PathBuf> {
    Some(autosave_dir()?.join("autosave.ltstudio"))
}

/// Per-process autosave path so multiple running instances never clobber or
/// delete each other's unsaved work.
pub fn autosave_path_for_pid(pid: u32) -> Option<PathBuf> {
    Some(autosave_dir()?.join(format!("autosave-{pid}.ltstudio")))
}

/// Replace `path` with `bytes` without ever leaving a truncated or partial
/// file behind (a crash, full disk or power loss during a plain write would
/// destroy the previously saved song). The data goes to a temporary file next
/// to `path`, is flushed to disk, and then replaces `path` with a rename. If
/// the rename fails (some platforms refuse to overwrite), the old file is
/// moved aside and restored when the second attempt fails too.
pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
        // No file name to derive a sibling from: fall back to a direct write.
        return fs::write(path, bytes);
    };
    let n = TMP_FILE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let temp = path.with_file_name(format!(".{name}.{}.{n}.{nanos}.part", std::process::id()));
    // `create_new` (O_EXCL) refuses symlinks and pre-existing files, so a
    // predictable temp name cannot redirect the write into another file.
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    drop(file);
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(first) => {
            // Some platforms refuse to rename over an existing file: move the
            // old file aside and retry, restoring it when the retry fails too.
            if !path.exists() {
                let _ = fs::remove_file(&temp);
                return Err(first);
            }
            let bak = temp.with_extension("bak");
            if fs::rename(path, &bak).is_err() {
                let _ = fs::remove_file(&temp);
                return Err(first);
            }
            if let Err(e) = fs::rename(&temp, path) {
                let _ = fs::rename(&bak, path);
                let _ = fs::remove_file(&temp);
                return Err(e);
            }
            let _ = fs::remove_file(&bak);
            Ok(())
        }
    }
}

/// Like [`write_file_atomic`], but for secrets such as API keys and bridge
/// tokens: on Unix the temporary file is created with mode `0o600` before any
/// bytes are written, so the secret is never briefly readable under a
/// permissive umask, and the temporary file refuses to reuse an existing path
/// (`O_EXCL`) so a pre-created symlink cannot redirect the write.
pub fn write_file_atomic_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
        // No file name to derive a sibling from: fall back to a direct private write.
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
        }
        return Ok(());
    };
    let n = TMP_FILE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let temp = path.with_file_name(format!(".{name}.{}.{n}.{nanos}.part", std::process::id()));
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&temp)?;
    if let Err(e) = file.write_all(bytes).and_then(|_| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    drop(file);
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(first) => {
            // Some platforms refuse to rename over an existing file: move the
            // old file aside and retry, restoring it when the retry fails too.
            if !path.exists() {
                let _ = fs::remove_file(&temp);
                return Err(first);
            }
            let bak = temp.with_extension("bak");
            if fs::rename(path, &bak).is_err() {
                let _ = fs::remove_file(&temp);
                return Err(first);
            }
            if let Err(e) = fs::rename(&temp, path) {
                let _ = fs::rename(&bak, path);
                let _ = fs::remove_file(&temp);
                return Err(e);
            }
            let _ = fs::remove_file(&bak);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_patterns_roundtrip_in_native_projects() {
        let mut m = Module::new(32);
        m.patterns[0] = Pattern::new(1024, 32);
        for cell in &mut m.patterns[0].cells {
            *cell = Cell {
                note: 49,
                instrument: 1,
                volume: 0x30,
                effect: 0x0f,
                param: 6,
                ..Cell::default()
            };
        }
        m.patterns[0].cells[17].sid_freq = 1234;
        m.patterns[0].cells[17].sid_ctrl = Some(0x40);
        assert!(xm::write_xm(&m).is_err());
        let bytes = encode_project(&m).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.patterns[0], m.patterns[0]);
    }

    #[test]
    fn long_unicode_names_end_at_a_character_boundary() {
        let mut m = Module::new(2);
        let name = format!("{}é", "a".repeat(MAX_EXACT_NAME_BYTES - 1));
        m.name = name.clone();
        m.tracker = name.clone();
        m.instruments[0].name = name.clone();
        m.instruments[0].samples.push(Sample {
            name,
            ..Sample::default()
        });
        let loaded = parse_project(&encode_project(&m).unwrap()).unwrap();
        let expected = "a".repeat(MAX_EXACT_NAME_BYTES - 1);
        assert_eq!(loaded.name, expected);
        assert_eq!(loaded.tracker, expected);
        assert_eq!(loaded.instruments[0].name, expected);
        assert_eq!(loaded.instruments[0].samples[0].name, expected);
    }

    #[test]
    fn project_roundtrip_preserves_playback_profile() {
        for profile in [
            PlaybackProfile::Native,
            PlaybackProfile::Xm,
            PlaybackProfile::Mod,
            PlaybackProfile::S3m,
            PlaybackProfile::It,
        ] {
            let mut m = Module::new(2);
            m.playback_profile = profile;
            let loaded = parse_project(&encode_project(&m).unwrap()).unwrap();
            assert_eq!(
                loaded.playback_profile, profile,
                "profile {profile:?} was not preserved"
            );
        }
    }

    use crate::model::{Module, Pattern};

    #[test]
    fn project_roundtrip_preserves_arranger() {
        let mut m = Module::new(4);
        m.name = "Arranger Test".into();
        m.patterns.push(Pattern::new(64, 4));
        m.orders = vec![0, 1];
        m.set_lane_ref(0, 2, LaneRef::Pattern(1));
        m.set_lane_ref(1, 0, LaneRef::Off);
        assert_eq!(m.arranger_override_count(), 2);
        let bytes = encode_project(&m).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.name, "Arranger Test");
        assert_eq!(loaded.orders, vec![0, 1]);
        assert_eq!(loaded.lane_ref(0, 2), LaneRef::Pattern(1));
        assert_eq!(loaded.lane_ref(1, 0), LaneRef::Off);
        assert_eq!(loaded.lane_ref(0, 0), LaneRef::Primary);
        assert_eq!(loaded.arranger_override_count(), 2);
    }

    #[test]
    fn project_roundtrip_preserves_channel_groups() {
        let mut m = Module::new(8);
        m.channel_groups = vec![
            ChannelGroup {
                name: "DRUMS".into(),
                start: 2,
                count: 4,
                collapsed: true,
            },
            ChannelGroup {
                name: "SYNTH".into(),
                start: 6,
                count: 2,
                collapsed: false,
            },
        ];
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.ends_with(b"GRPS") || bytes.len() > 64);
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.channel_groups, m.channel_groups);
        assert!(loaded.pattern_lanes().contains(&PatternLane::Group(0)));
        assert!(!loaded.pattern_lanes().contains(&PatternLane::Channel(2)));
        // The expanded group has no lane of its own; its members are inline.
        assert!(!loaded.pattern_lanes().contains(&PatternLane::Group(1)));
        assert!(loaded.pattern_lanes().contains(&PatternLane::Channel(6)));
    }

    #[test]
    fn project_roundtrip_preserves_instrument_groups() {
        let mut m = Module::new(8);
        m.instrument_groups = vec![
            InstrumentGroup {
                name: "DRUMKIT".into(),
                start: 0,
                count: 4,
                collapsed: true,
            },
            InstrumentGroup {
                name: "LEADS".into(),
                start: 10,
                count: 3,
                collapsed: false,
            },
        ];
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"IGRP"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.instrument_groups, m.instrument_groups);
        let lanes = loaded.instrument_lanes();
        assert!(lanes.contains(&InstrumentLane::Group(0)));
        assert!(!lanes.contains(&InstrumentLane::Instrument(0)));
        assert!(lanes.contains(&InstrumentLane::Instrument(10)));
    }

    #[test]
    fn project_roundtrip_preserves_both_group_chunks() {
        let mut m = Module::new(8);
        m.channel_groups = vec![ChannelGroup {
            name: "CHANNELS".into(),
            start: 0,
            count: 2,
            collapsed: false,
        }];
        m.instrument_groups = vec![InstrumentGroup {
            name: "KIT".into(),
            start: 2,
            count: 3,
            collapsed: false,
        }];
        let bytes = encode_project(&m).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.channel_groups, m.channel_groups);
        assert_eq!(loaded.instrument_groups, m.instrument_groups);
    }

    #[test]
    fn project_roundtrip_preserves_grid_device() {
        let mut m = Module::new(12);
        m.channel_groups = vec![ChannelGroup {
            name: "KIT".into(),
            start: 4,
            count: 3,
            collapsed: false,
        }];
        m.grids = vec![GridDevice {
            name: "KIT".into(),
            base_channel: 4,
            columns: vec![1, 2, 3],
            notes: vec![DEFAULT_GRID_NOTE, 37, DEFAULT_GRID_NOTE],
            scale_root: 0,
            scale: 0,
        }];
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"GRDS"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.grids, m.grids);
        assert_eq!(loaded.channel_groups, m.channel_groups);
    }

    #[test]
    fn project_roundtrip_preserves_multiple_grid_instruments() {
        let mut m = Module::new(16);
        m.grids = vec![
            GridDevice {
                name: "DRUMS".into(),
                base_channel: 0,
                columns: vec![1, 2, 3, 4],
                notes: vec![DEFAULT_GRID_NOTE, 37, 38, 39],
                scale_root: 0,
                scale: 0,
            },
            GridDevice {
                name: "SYNTH".into(),
                base_channel: 8,
                columns: vec![5, 6],
                notes: vec![40, 41],
                scale_root: 0,
                scale: 0,
            },
        ];
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"GRDS"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.grids, m.grids);
    }

    #[test]
    fn project_roundtrip_preserves_grid_scale_single_and_multiple() {
        let mut m = Module::new(16);
        m.grids = vec![GridDevice {
            name: "SCALE".into(),
            base_channel: 4,
            columns: vec![1, 2],
            notes: vec![DEFAULT_GRID_NOTE, 52],
            scale_root: 2,
            scale: 1,
        }];
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"GRDS"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.grids, m.grids);

        let mut multi = Module::new(16);
        multi.grids = vec![
            GridDevice {
                name: "FREE".into(),
                base_channel: 0,
                columns: vec![1, 2],
                notes: vec![DEFAULT_GRID_NOTE, DEFAULT_GRID_NOTE],
                scale_root: 0,
                scale: 0,
            },
            GridDevice {
                name: "KEYED".into(),
                base_channel: 4,
                columns: vec![3, 4],
                notes: vec![DEFAULT_GRID_NOTE, 55],
                scale_root: 9,
                scale: 2,
            },
        ];
        let bytes = encode_project(&multi).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"GRDS"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.grids, multi.grids);
    }

    #[test]
    fn project_v2_roundtrips_grid_notes_scale_and_sid_chunks_together() {
        let mut m = Module::new(8);
        m.grids = vec![GridDevice {
            name: "SYNTH".into(),
            base_channel: 0,
            columns: vec![1, 2],
            notes: vec![40, 52],
            scale_root: 2,
            scale: 1,
        }];
        let mut cell = m.patterns[0].get(0, 0, 8);
        // Partial SIDR cell: only sid_ctrl set, sid_ad/sid_sr left as None.
        cell.sid_ctrl = Some(0x22);
        m.patterns[0].set(0, 0, 8, cell);
        let mut params = crate::synth::SoundParams::defaults(crate::synth::SoundModel::Sid);
        params.sid.waveform = 3;
        let smp = crate::synth::generate_sound(&params, "SID");
        m.instruments[0].samples.push(smp);

        let bytes = encode_project(&m).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.grids, m.grids);
        let rc = loaded.patterns[0].get(0, 0, 8);
        assert_eq!(rc.sid_ad, None);
        assert_eq!(rc.sid_sr, None);
        assert_eq!(rc.sid_ctrl, Some(0x22));
        assert!(loaded.instruments[0].samples[0].generator.is_some());
    }

    #[test]
    fn project_without_groups_stays_legacy_compatible() {
        let mut m = Module::new(4);
        m.name = "No Groups".into();
        let bytes = encode_project(&m).unwrap();
        assert!(!bytes.windows(4).any(|w| w == b"GRPS"));
        assert!(!bytes.windows(4).any(|w| w == b"IGRP"));
        assert!(!bytes.windows(4).any(|w| w == b"GRDS"));
        let loaded = parse_project(&bytes).unwrap();
        assert!(loaded.channel_groups.is_empty());
        assert!(loaded.instrument_groups.is_empty());
        assert!(loaded.grids.is_empty());
    }

    #[test]
    fn project_roundtrip_preserves_sound_lab_recipes() {
        let mut m = Module::new(2);
        m.name = "Recipes".into();
        m.orders = vec![0];
        m.patterns.push(Pattern::new(16, 2));
        let synth_params = crate::synth::preset_params(1); // Saw Bass
        let synth_sample = crate::synth::generate_sound(&synth_params, "Saw Bass");
        m.instruments[0].name = "Saw Bass".into();
        m.instruments[0].sample_map = [0; 96];
        m.instruments[0].samples.push(synth_sample);
        let mut drum_params = crate::synth::preset_params(6); // Kick
        drum_params.seed = 99;
        let drum_sample = crate::synth::generate_sound(&drum_params, "Kick");
        m.instruments[1].name = "Kick".into();
        m.instruments[1].sample_map = [0; 96];
        m.instruments[1].samples.push(drum_sample);

        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"SNDG"));
        let loaded = parse_project(&bytes).unwrap();
        let r0 = loaded.instruments[0].samples[0]
            .generator
            .as_deref()
            .expect("synth recipe preserved");
        assert_eq!(*r0, synth_params);
        let r1 = loaded.instruments[1].samples[0]
            .generator
            .as_deref()
            .expect("drum recipe preserved");
        assert_eq!(*r1, drum_params);
        assert_eq!(r1.seed, 99);
        // Plain audio samples stay recipe-less.
        let mut plain = m.clone();
        plain.instruments[0].samples[0].generator = None;
        let bytes = encode_project(&plain).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert!(loaded.instruments[0].samples[0].generator.is_none());
    }

    #[test]
    fn project_cscl_custom_scales_roundtrip_with_scal_and_grid() {
        let mut m = Module::new(8);
        m.custom_scales
            .push(CustomScale::from_intervals("ACID TRIT", &[0, 3, 6, 7, 10]));
        let custom_idx = JAM_SCALES.len();
        m.grids = vec![GridDevice {
            name: "ACID".into(),
            base_channel: 0,
            columns: vec![1],
            notes: vec![37],
            scale_root: 0,
            scale: 0,
        }];
        m.set_song_scale(2, custom_idx, true);
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"CSCL"));
        assert!(bytes.windows(4).any(|w| w == b"SCAL"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.custom_scales, m.custom_scales);
        assert_eq!(loaded.scale_root_pc(), 2);
        assert_eq!(loaded.scale_idx(), custom_idx);
        assert!(loaded.scale_lock);
        assert_eq!(loaded.grids[0].scale_idx(), custom_idx);
    }

    #[test]
    fn project_scal_chunk_roundtrips_and_syncs_grids() {
        let mut m = Module::new(8);
        m.grids = vec![GridDevice {
            name: "ACID".into(),
            base_channel: 0,
            columns: vec![1],
            notes: vec![37],
            scale_root: 0,
            scale: 0,
        }];
        m.set_song_scale(5, 3, true); // F DORIAN, locked
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"SCAL"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.scale_root_pc(), 5);
        assert_eq!(loaded.scale_idx(), 3);
        assert!(loaded.scale_lock);
        assert_eq!(loaded.grids[0].scale_root_pc(), 5);
        assert_eq!(loaded.grids[0].scale_idx(), 3);
    }

    #[test]
    fn project_rejects_bad_magic_and_version() {
        assert!(parse_project(b"not a project").is_err());
        let mut m = Module::new(4);
        m.set_lane_ref(0, 1, LaneRef::Off);
        let mut bytes = encode_project(&m).unwrap();
        bytes[16] = 99; // corrupt version
        assert!(parse_project(&bytes).is_err());
    }

    #[test]
    fn project_preserves_stereo_pcm_losslessly_with_mono_xm_fallback() {
        let mut m = Module::new(4);
        let stereo = vec![0.8f32, -0.3, 0.1, 0.6, -0.5, 0.25];
        m.instruments[0] = Instrument {
            name: "Stereo".into(),
            sample_map: [0; 96],
            samples: vec![Sample {
                name: "st".into(),
                data: Pcm::from_interleaved_stereo(stereo.clone()),
                volume: 64,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"STRS"));
        let loaded = parse_project(&bytes).unwrap();
        let smp = &loaded.instruments[0].samples[0];
        assert!(smp.is_stereo());
        assert_eq!(smp.frames(), 3);
        assert_eq!(smp.data.stereo_slice().unwrap(), stereo.as_slice());

        // The embedded XM image stores a mono downmix fallback.
        let xm_bytes = xm::write_xm(&m).unwrap();
        let from_xm = xm::parse_xm(&xm_bytes).unwrap();
        let fallback = &from_xm.instruments[0].samples[0];
        assert!(fallback.data.is_mono());
        assert_eq!(fallback.frames(), 3);
        let downmix = [0.25f32, 0.35, -0.125];
        for (got, want) in fallback.data.mono_slice().unwrap().iter().zip(downmix) {
            assert!((got - want).abs() < 1e-3, "{got} vs {want}");
        }
    }

    #[test]
    fn project_preserves_samples_longer_than_xm_export_limit() {
        let frames = crate::model::EXPORT_MAX_SAMPLE_FRAMES + 37;
        let mut m = Module::new(4);
        m.instruments[0] = Instrument {
            name: "Long".into(),
            sample_map: [0; 96],
            samples: vec![Sample {
                name: "long".into(),
                data: vec![0.2f32; frames].into(),
                volume: 64,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"STRS"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.instruments[0].samples[0].frames(), frames);
        assert!(loaded.instruments[0].samples[0].data.is_mono());
        assert_eq!(loaded.instruments[0].samples[0].data.raw()[0], 0.2);
        // XM export itself still truncates to the legacy limit.
        let xm_bytes = xm::write_xm(&m).unwrap();
        let from_xm = xm::parse_xm(&xm_bytes).unwrap();
        assert_eq!(
            from_xm.instruments[0].samples[0].frames(),
            crate::model::EXPORT_MAX_SAMPLE_FRAMES
        );
    }

    #[test]
    fn project_roundtrip_preserves_long_sample_loop_points() {
        let mut m = Module::new(2);
        let frames = crate::model::EXPORT_MAX_SAMPLE_FRAMES + 128;
        let loop_start = (crate::model::EXPORT_MAX_SAMPLE_FRAMES + 20) as u32;
        m.instruments[0].samples.push(Sample {
            name: "Long Loop".into(),
            data: Pcm::from_vec(vec![0.25; frames]),
            loop_start,
            loop_length: 64,
            loop_type: LoopType::Forward,
            bits: 16,
            ..Sample::default()
        });
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"STRS"));
        assert!(!bytes.windows(4).any(|w| w == b"STRL"));
        let loaded = parse_project(&bytes).unwrap();
        let s = &loaded.instruments[0].samples[0];
        assert_eq!(s.frames(), frames);
        assert_eq!(
            (s.loop_start, s.loop_length, s.loop_type),
            (loop_start, 64, LoopType::Forward)
        );
    }

    #[test]
    fn project_roundtrip_keeps_per_grid_scales_with_song_scale() {
        let mut m = Module::new(16);
        m.grids = vec![
            GridDevice {
                name: "FREE".into(),
                base_channel: 0,
                columns: vec![1, 2],
                notes: vec![DEFAULT_GRID_NOTE, 40],
                scale_root: 0,
                scale: 0,
            },
            GridDevice {
                name: "KEYED".into(),
                base_channel: 4,
                columns: vec![3, 4],
                notes: vec![DEFAULT_GRID_NOTE, 55],
                scale_root: 9,
                scale: 2,
            },
        ];
        // Song-level scale differs from both grids; SCAL must not overwrite
        // the per-grid scales stored in GRDS.
        m.scale_root = 2;
        m.scale = 1;
        m.scale_lock = true;
        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"GRDS"));
        assert!(bytes.windows(4).any(|w| w == b"SCAL"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.grids, m.grids);
        assert_eq!(
            (loaded.scale_root, loaded.scale, loaded.scale_lock),
            (2, 1, true)
        );
    }

    #[test]
    fn project_v1_is_rejected() {
        let mut bytes = encode_project(&Module::new(2)).unwrap();
        bytes[16..20].copy_from_slice(&1u32.to_le_bytes());
        let err = parse_project(&bytes).unwrap_err().to_string();
        assert!(
            err.contains("unsupported LoomTrak Studio project version 1"),
            "{err}"
        );
    }

    #[test]
    fn project_preserves_names_float_mono_fadeout_and_empty_ins_meta() {
        let mut m = Module::new(4);
        m.name = "Midnight Acid — Extended Full UTF-8 Song Title".into();
        m.tracker = "My Custom Tracker Engine v9.9.9".into();
        m.instruments[0].name = "Lead Synth — Super Long Unicode Name".into();
        m.instruments[0].fadeout = 20_000;
        let mono_float = vec![0.1234567_f32, -0.7654321_f32, 0.00001_f32, 0.5_f32];
        let smp = Sample {
            name: "Exact Float Mono Layer — Long UTF-8 Name".into(),
            data: Pcm::from_vec(mono_float.clone()),
            loop_type: LoopType::Forward,
            loop_start: 1,
            loop_length: 2,
            ..Sample::default()
        };
        m.instruments[0].samples.push(smp);

        // Sample-less instrument carrying envelopes, vibrato, and fadeout.
        m.instruments[1].name = "Pure SID Shell   ".into(); // trailing spaces
        m.instruments[1].fadeout = 3000;
        m.instruments[1].vol_env = Envelope {
            points: vec![(0, 64), (10, 32), (25, 0)],
            sustain: 1,
            loop_start: 0,
            loop_end: 2,
            flags: EnvelopeFlag::On as u8 | EnvelopeFlag::Sustain as u8,
        };
        m.instruments[1].pan_env = Envelope {
            points: vec![(0, 16), (16, 48)],
            sustain: 0,
            loop_start: 0,
            loop_end: 1,
            flags: EnvelopeFlag::On as u8,
        };
        m.instruments[1].vibrato = Vibrato {
            kind: 2,
            sweep: 12,
            depth: 7,
            rate: 31,
        };

        let bytes = encode_project(&m).unwrap();
        assert!(bytes.windows(4).any(|w| w == b"NAME"));
        assert!(bytes.windows(4).any(|w| w == b"FADE"));
        assert!(bytes.windows(4).any(|w| w == b"INSM"));
        assert!(bytes.windows(4).any(|w| w == b"STRS"));
        assert!(!bytes.windows(4).any(|w| w == b"STRL"));

        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.name, m.name);
        assert_eq!(loaded.tracker, m.tracker);
        assert_eq!(loaded.instruments[0].name, m.instruments[0].name);
        assert_eq!(loaded.instruments[0].fadeout, 20_000);
        assert_eq!(
            loaded.instruments[0].samples[0].name,
            m.instruments[0].samples[0].name
        );
        assert_eq!(
            loaded.instruments[0].samples[0].data.raw(),
            mono_float.as_slice()
        );
        assert_eq!(
            loaded.instruments[0].samples[0].loop_type,
            LoopType::Forward
        );
        assert_eq!(loaded.instruments[0].samples[0].loop_start, 1);
        assert_eq!(loaded.instruments[0].samples[0].loop_length, 2);

        assert_eq!(loaded.instruments[1].name, "Pure SID Shell   ");
        assert_eq!(loaded.instruments[1].fadeout, 3000);
        assert_eq!(loaded.instruments[1].vol_env, m.instruments[1].vol_env);
        assert_eq!(loaded.instruments[1].pan_env, m.instruments[1].pan_env);
        assert_eq!(loaded.instruments[1].vibrato, m.instruments[1].vibrato);
    }
}
