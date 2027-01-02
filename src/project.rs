//! Native LoomTrak Studio project container (`.ltstudio`).
//!
//! The container is a small header followed by typed chunks:
//!
//! - `HEAD`: song metadata, order list, playback profile and Song Arranger.
//! - `PATT`: patterns and every cell field, including hidden SID automation.
//! - `INST`: instruments, envelopes, SID patches, sample metadata, exact PCM
//!   and Sound Lab generator recipes.
//! - Optional metadata chunks (omitted when at their defaults):
//!   `GRPS`/`IGRP` groups, `GRDS` GRID devices, `CSCL`/`SCAL` scales,
//!   `MFX1` Master FX, `MIXR` routing/automation/macros/MIDI, `MIXS`
//!   per-song mixer/limiter state and `ENVC` optional non-linear envelope curves.
//!
//! All names are stored as exact UTF-8, sample PCM is stored as exact `f32`
//! (mono or interleaved stereo), and every module field is represented
//! natively. Files remain self-contained.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{format_err, Ft2Error, Result};
use crate::model::*;

/// File extension used for LoomTrak Studio projects.
pub const PROJECT_EXT: &str = "ltstudio";

const MAGIC: &[u8; 16] = b"LOOMTRAK-STUDIO\0";
const VERSION: u32 = 1;
const MAX_NAME_BYTES: usize = 4096;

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

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Cursor { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn take(&mut self, n: usize, what: &str) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|&e| e <= self.data.len())
            .ok_or_else(|| Ft2Error::Format(format!("truncated LoomTrak Studio project {what}")))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u8(&mut self, what: &str) -> Result<u8> {
        Ok(self.take(1, what)?[0])
    }

    fn u16(&mut self, what: &str) -> Result<u16> {
        let b = self.take(2, what)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self, what: &str) -> Result<u32> {
        let b = self.take(4, what)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn string(&mut self, what: &str) -> Result<String> {
        let len = self.u32(what)? as usize;
        if len > MAX_NAME_BYTES {
            return format_err(format!("invalid LoomTrak Studio project {what} name"));
        }
        let bytes = self.take(len, what)?;
        String::from_utf8(bytes.to_vec())
            .map_err(|_| Ft2Error::Format(format!("invalid UTF-8 in project {what} name")))
    }

    fn finish(&self, what: &str) -> Result<()> {
        if self.pos != self.data.len() {
            return format_err(format!(
                "LoomTrak Studio project {what} chunk length mismatch"
            ));
        }
        Ok(())
    }
}

fn name_bytes(name: &str) -> &[u8] {
    let mut end = name.len().min(MAX_NAME_BYTES);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name.as_bytes()[..end]
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_string(out: &mut Vec<u8>, s: &str) {
    let b = name_bytes(s);
    push_u32(out, b.len() as u32);
    out.extend_from_slice(b);
}

fn push_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) -> Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| Ft2Error::Format("LoomTrak Studio project chunk too large".into()))?;
    out.extend_from_slice(tag);
    push_u32(out, len);
    out.extend_from_slice(payload);
    Ok(())
}

fn write_envelope(out: &mut Vec<u8>, env: &Envelope) {
    let count = env.points.len().min(MAX_ENVELOPE_POINTS);
    out.push(count as u8);
    for &(tick, val) in env.points.iter().take(count) {
        push_u16(out, tick);
        push_u16(out, val);
    }
    out.push(env.sustain);
    out.push(env.loop_start);
    out.push(env.loop_end);
    out.push(env.flags);
}

fn read_envelope(c: &mut Cursor<'_>, what: &str) -> Result<Envelope> {
    let count = c.u8(what)? as usize;
    if count > MAX_ENVELOPE_POINTS {
        return format_err(format!(
            "LoomTrak Studio project {what} point count exceeds limit"
        ));
    }
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        let tick = c.u16(what)?;
        let val = c.u16(what)?;
        points.push((tick, val));
    }
    let sustain = c.u8(what)?;
    let loop_start = c.u8(what)?;
    let loop_end = c.u8(what)?;
    let flags = c.u8(what)?;
    Ok(Envelope {
        points,
        curves: Vec::new(),
        sustain,
        loop_start,
        loop_end,
        flags,
    })
}

/// Optional `ENVC` chunk: non-linear segment curves for instrument envelopes.
/// Omitted when every segment is linear, so existing linear projects stay
/// byte-identical and older files load with linear envelopes.
fn write_envelope_curves(module: &Module) -> Option<Vec<u8>> {
    let entries: Vec<usize> = module
        .instruments
        .iter()
        .take(MAX_INSTRUMENTS)
        .enumerate()
        .filter(|(_, ins)| ins.vol_env.has_curves() || ins.pan_env.has_curves())
        .map(|(idx, _)| idx)
        .collect();
    if entries.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    push_u32(&mut out, entries.len() as u32);
    for idx in entries {
        push_u32(&mut out, idx as u32);
        let ins = &module.instruments[idx];
        for env in [&ins.vol_env, &ins.pan_env] {
            let count = env.point_count();
            out.push(count as u8);
            for i in 0..count {
                out.push(env.curve_at(i) as u8);
            }
        }
    }
    Some(out)
}

fn apply_envelope_curves(module: &mut Module, payload: &[u8]) -> Result<()> {
    let mut c = Cursor::new(payload);
    let count = c.u32("ENVC")? as usize;
    if count > module.instruments.len() {
        return format_err("LoomTrak Studio project ENVC entry count exceeds instruments");
    }
    for _ in 0..count {
        let idx = c.u32("ENVC")? as usize;
        if idx >= module.instruments.len() {
            return format_err("invalid LoomTrak Studio project ENVC instrument index");
        }
        let ins = &mut module.instruments[idx];
        for (env, what) in [
            (&mut ins.vol_env, "ENVC volume envelope"),
            (&mut ins.pan_env, "ENVC pan envelope"),
        ] {
            let n = c.u8(what)? as usize;
            if n > MAX_ENVELOPE_POINTS || n != env.point_count() {
                return format_err(format!(
                    "LoomTrak Studio project {what} curve count mismatch"
                ));
            }
            let mut curves = Vec::with_capacity(n);
            for _ in 0..n {
                curves.push(c.u8(what)? as i8);
            }
            env.curves = curves;
            env.sync_curves();
        }
    }
    c.finish("ENVC")?;
    Ok(())
}

fn write_group_records(out: &mut Vec<u8>, groups: &[(String, usize, usize, bool)]) {
    push_u32(out, groups.len() as u32);
    for (name, start, count, collapsed) in groups {
        push_string(out, name);
        push_u32(out, *start as u32);
        push_u32(out, *count as u32);
        out.push(u8::from(*collapsed));
    }
}

fn read_group_records(
    c: &mut Cursor<'_>,
    max: usize,
    label: &str,
) -> Result<Vec<(String, usize, usize, bool)>> {
    let count = c.u32(label)? as usize;
    if count > max {
        return format_err(format!(
            "LoomTrak Studio project {label} group count exceeds limit"
        ));
    }
    let mut groups = Vec::with_capacity(count);
    for _ in 0..count {
        let name = c.string(label)?;
        let start = c.u32(label)? as usize;
        let n = c.u32(label)? as usize;
        let collapsed = match c.u8(label)? {
            0 => false,
            1 => true,
            other => {
                return format_err(format!(
                    "invalid LoomTrak Studio project {label} group flag {other}"
                ))
            }
        };
        groups.push((name, start, n, collapsed));
    }
    Ok(groups)
}

fn write_grids(out: &mut Vec<u8>, grids: &[GridDevice]) {
    push_u32(out, grids.len() as u32);
    for grid in grids {
        push_string(out, &grid.name);
        push_u32(out, grid.base_channel as u32);
        push_u32(out, grid.columns.len() as u32);
        for &col in &grid.columns {
            push_u16(out, col);
        }
        for col in 0..grid.columns.len() {
            out.push(grid.root_note(col));
        }
    }
    for grid in grids {
        out.push(grid.scale_root_pc());
        out.push(grid.scale_idx() as u8);
    }
}

fn read_grids(c: &mut Cursor<'_>) -> Result<Vec<GridDevice>> {
    let count = c.u32("GRID")? as usize;
    if count == 0 || count > c.remaining() / 8 {
        return format_err("invalid LoomTrak Studio project GRID count");
    }
    let mut grids = Vec::with_capacity(count);
    for _ in 0..count {
        let name = c.string("GRID")?;
        let base_channel = c.u32("GRID")? as usize;
        let column_count = c.u32("GRID")? as usize;
        if column_count == 0
            || column_count > MAX_CHANNELS
            || base_channel >= MAX_CHANNELS
            || base_channel
                .checked_add(column_count)
                .is_none_or(|end| end > MAX_CHANNELS)
            || column_count > c.remaining() / 3
        {
            return format_err("invalid LoomTrak Studio project GRID channels");
        }
        let mut columns = Vec::with_capacity(column_count);
        for _ in 0..column_count {
            let ins = c.u16("GRID")?;
            if ins == 0 || ins as usize > MAX_INSTRUMENTS {
                return format_err("invalid LoomTrak Studio project GRID instrument");
            }
            columns.push(ins);
        }
        let mut notes = Vec::with_capacity(column_count);
        for _ in 0..column_count {
            let n = c.u8("GRID")?;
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
    for grid in &mut grids {
        let root = c.u8("GRID scale")?;
        let scale = c.u8("GRID scale")?;
        if root >= 12 || scale as usize >= JAM_SCALES.len() + MAX_CUSTOM_SCALES {
            return format_err("invalid LoomTrak Studio project GRID scale");
        }
        grid.scale_root = root;
        grid.scale = scale;
    }
    Ok(grids)
}

fn write_head(module: &Module, channels: usize) -> Vec<u8> {
    let mut head = Vec::new();
    push_string(&mut head, &module.name);
    push_string(&mut head, &module.tracker);
    push_u16(&mut head, module.version);
    push_u32(&mut head, channels as u32);
    let order_count = module.orders.len().min(MAX_ORDERS);
    push_u32(&mut head, order_count as u32);
    for &o in module.orders.iter().take(order_count) {
        push_u16(&mut head, o);
    }
    push_u16(&mut head, module.restart_pos);
    push_u16(&mut head, module.flags);
    head.push(module.playback_profile.to_u8());
    push_u16(&mut head, module.speed);
    push_u16(&mut head, module.bpm);
    match &module.arranger {
        Some(arr) => {
            head.push(1);
            let slots = arr.slots.len().min(MAX_ORDERS);
            push_u32(&mut head, slots as u32);
            push_u32(&mut head, channels as u32);
            for slot in 0..slots {
                for ch in 0..channels {
                    let lane = arr
                        .slots
                        .get(slot)
                        .and_then(|l| l.get(ch))
                        .copied()
                        .unwrap_or(LaneRef::Primary);
                    match lane {
                        LaneRef::Primary => head.push(0),
                        LaneRef::Off => head.push(1),
                        LaneRef::Pattern(p) => {
                            head.push(2);
                            push_u16(&mut head, p);
                        }
                    }
                }
            }
        }
        None => head.push(0),
    }
    head
}

fn write_patterns(module: &Module, channels: usize) -> Vec<u8> {
    let mut out = Vec::new();
    push_u32(&mut out, module.patterns.len() as u32);
    for pattern in &module.patterns {
        let rows = pattern.rows.clamp(1, MAX_ROWS);
        push_u32(&mut out, rows as u32);
        for row in 0..rows {
            for ch in 0..channels {
                let cell = pattern.get(row, ch, channels);
                let base = cell.note != 0
                    || cell.instrument != 0
                    || cell.volume != 0
                    || cell.effect != 0
                    || cell.param != 0;
                let mut mask = 0u8;
                if base {
                    mask |= 0x01;
                }
                if cell.sid_freq != 0 {
                    mask |= 0x02;
                }
                if cell.sid_pw != 0 {
                    mask |= 0x04;
                }
                if cell.sid_mod_freq != 0 {
                    mask |= 0x08;
                }
                if cell.sid_ad.is_some() {
                    mask |= 0x10;
                }
                if cell.sid_sr.is_some() {
                    mask |= 0x20;
                }
                if cell.sid_ctrl.is_some() {
                    mask |= 0x40;
                }
                out.push(mask);
                if base {
                    out.push(cell.note);
                    push_u16(&mut out, cell.instrument);
                    out.extend_from_slice(&[cell.volume, cell.effect, cell.param]);
                }
                if mask & 0x02 != 0 {
                    push_u16(&mut out, cell.sid_freq);
                }
                if mask & 0x04 != 0 {
                    push_u16(&mut out, cell.sid_pw);
                }
                if mask & 0x08 != 0 {
                    push_u16(&mut out, cell.sid_mod_freq);
                }
                if mask & 0x10 != 0 {
                    out.push(cell.sid_ad.unwrap_or(0));
                }
                if mask & 0x20 != 0 {
                    out.push(cell.sid_sr.unwrap_or(0));
                }
                if mask & 0x40 != 0 {
                    out.push(cell.sid_ctrl.unwrap_or(0));
                }
            }
        }
    }
    out
}

fn write_instruments(module: &Module) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let count = module.instruments.len().min(MAX_INSTRUMENTS);
    push_u32(&mut out, count as u32);
    for ins in module.instruments.iter().take(count) {
        push_string(&mut out, &ins.name);
        out.extend_from_slice(&ins.sample_map);
        write_envelope(&mut out, &ins.vol_env);
        write_envelope(&mut out, &ins.pan_env);
        out.push(ins.vibrato.kind);
        out.push(ins.vibrato.sweep);
        out.push(ins.vibrato.depth);
        out.push(ins.vibrato.rate);
        push_u16(&mut out, ins.fadeout);
        match &ins.sid {
            Some(patch) => {
                out.push(1);
                crate::sid::encode_patch(patch, &mut out);
            }
            None => out.push(0),
        }
        let samples = ins.samples.iter().take(MAX_SAMPLES_PER_INSTRUMENT);
        push_u32(&mut out, samples.len() as u32);
        for smp in samples {
            push_string(&mut out, &smp.name);
            out.push(smp.volume);
            out.push(smp.finetune as u8);
            out.push(smp.panning);
            out.push(smp.rel_note as u8);
            push_u32(&mut out, smp.loop_start);
            push_u32(&mut out, smp.loop_length);
            out.push(match smp.loop_type {
                LoopType::None => 0,
                LoopType::Forward => 1,
                LoopType::PingPong => 2,
            });
            out.push(smp.bits);
            let pcm_channels = smp.data.channels() as u8;
            let frames = u32::try_from(smp.data.frames()).map_err(|_| {
                Ft2Error::Format("LoomTrak Studio project sample is too long".into())
            })?;
            out.push(pcm_channels);
            push_u32(&mut out, frames);
            for &v in smp.data.raw() {
                out.extend_from_slice(&v.to_le_bytes());
            }
            match &smp.generator {
                Some(params) => {
                    out.push(1);
                    crate::synth::encode_sound_params(params, &mut out);
                }
                None => out.push(0),
            }
        }
    }
    Ok(out)
}

/// Serialize a module as a native `.ltstudio` project container.
pub fn encode_project(module: &Module) -> Result<Vec<u8>> {
    if module.patterns.len() > MAX_PATTERNS {
        return format_err(format!(
            "LoomTrak Studio project has {} patterns (limit {})",
            module.patterns.len(),
            MAX_PATTERNS
        ));
    }
    let channels = module.channels.max(1);
    let mut out = Vec::with_capacity(8192);
    out.extend_from_slice(MAGIC);
    push_u32(&mut out, VERSION);

    let head = write_head(module, channels);
    push_chunk(&mut out, b"HEAD", &head)?;
    let patterns = write_patterns(module, channels);
    push_chunk(&mut out, b"PATT", &patterns)?;
    let instruments = write_instruments(module)?;
    push_chunk(&mut out, b"INST", &instruments)?;

    if !module.channel_groups.is_empty() {
        let mut chunk = Vec::new();
        let groups: Vec<(String, usize, usize, bool)> = module
            .channel_groups
            .iter()
            .map(|g| (g.name.clone(), g.start, g.count, g.collapsed))
            .collect();
        write_group_records(&mut chunk, &groups);
        push_chunk(&mut out, b"GRPS", &chunk)?;
    }
    if !module.instrument_groups.is_empty() {
        let mut chunk = Vec::new();
        let groups: Vec<(String, usize, usize, bool)> = module
            .instrument_groups
            .iter()
            .map(|g| (g.name.clone(), g.start, g.count, g.collapsed))
            .collect();
        write_group_records(&mut chunk, &groups);
        push_chunk(&mut out, b"IGRP", &chunk)?;
    }
    if !module.grids.is_empty() {
        let mut chunk = Vec::new();
        write_grids(&mut chunk, &module.grids);
        push_chunk(&mut out, b"GRDS", &chunk)?;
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
            push_u16(&mut chunk, clean.mask);
        }
        push_chunk(&mut out, b"CSCL", &chunk)?;
    }
    if module.scale_root_pc() != 0 || module.scale_idx() != 0 || module.scale_lock {
        let flags = u8::from(module.scale_lock);
        let chunk = [module.scale_root_pc(), module.scale_idx() as u8, flags];
        push_chunk(&mut out, b"SCAL", &chunk)?;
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
    if let Some(chunk) = write_envelope_curves(module) {
        push_chunk(&mut out, b"ENVC", &chunk)?;
    }
    Ok(out)
}

fn set_once<'a>(slot: &mut Option<&'a [u8]>, value: &'a [u8], tag: &str) -> Result<()> {
    if slot.is_some() {
        return format_err(format!("duplicate LoomTrak Studio project chunk '{tag}'"));
    }
    *slot = Some(value);
    Ok(())
}

fn parse_head(payload: &[u8]) -> Result<Module> {
    let mut c = Cursor::new(payload);
    let name = c.string("song")?;
    let tracker = c.string("tracker")?;
    let version = c.u16("module version")?;
    let channels = c.u32("channel count")? as usize;
    if channels == 0 || channels > MAX_CHANNELS {
        return format_err(format!(
            "unsupported LoomTrak Studio project channel count {channels} (maximum {MAX_CHANNELS})"
        ));
    }
    let order_count = c.u32("order count")? as usize;
    if order_count > MAX_ORDERS {
        return format_err("LoomTrak Studio project order count exceeds limit");
    }
    let mut orders = Vec::with_capacity(order_count);
    for _ in 0..order_count {
        orders.push(c.u16("order")?);
    }
    let restart_pos = c.u16("restart position")?;
    let flags = c.u16("module flags")?;
    let profile_raw = c.u8("playback profile")?;
    let Some(playback_profile) = PlaybackProfile::from_u8(profile_raw) else {
        return format_err("invalid LoomTrak Studio project playback profile");
    };
    let speed = c.u16("speed")?;
    let bpm = c.u16("bpm")?;
    let arranger = match c.u8("arranger flag")? {
        0 => None,
        1 => {
            let slots = c.u32("arranger slots")? as usize;
            let arr_channels = c.u32("arranger channels")? as usize;
            if slots > MAX_ORDERS || arr_channels == 0 || arr_channels > MAX_CHANNELS {
                return format_err("LoomTrak Studio project arranger exceeds tracker limits");
            }
            // Each lane occupies at least one tag byte; verify before allocating.
            if slots
                .checked_mul(arr_channels)
                .is_none_or(|bytes| bytes > c.remaining())
            {
                return format_err("truncated LoomTrak Studio project arranger lanes");
            }
            let mut lanes = Vec::with_capacity(slots);
            for _ in 0..slots {
                let mut row = Vec::with_capacity(arr_channels);
                for _ in 0..arr_channels {
                    let tag = c.u8("arranger lane")?;
                    let lane = match tag {
                        0 => LaneRef::Primary,
                        1 => LaneRef::Off,
                        2 => LaneRef::Pattern(c.u16("arranger lane pattern")?),
                        _ => return format_err(format!("invalid arranger lane tag {tag}")),
                    };
                    row.push(lane);
                }
                lanes.push(row);
            }
            Some(Arranger { slots: lanes })
        }
        other => {
            return format_err(format!(
                "invalid LoomTrak Studio project arranger flag {other}"
            ))
        }
    };
    c.finish("HEAD")?;

    let mut module = Module::new(channels);
    module.channels = channels;
    module.name = name;
    module.tracker = tracker;
    module.version = version;
    module.orders = orders;
    module.restart_pos = restart_pos;
    module.flags = flags;
    module.playback_profile = playback_profile;
    module.speed = speed;
    module.bpm = bpm;
    module.arranger = arranger;
    Ok(module)
}

fn parse_patterns(payload: &[u8], channels: usize) -> Result<Vec<Pattern>> {
    let mut c = Cursor::new(payload);
    let count = c.u32("pattern count")? as usize;
    if count > MAX_PATTERNS {
        return format_err("LoomTrak Studio project pattern count exceeds limit");
    }
    let mut patterns = Vec::with_capacity(count);
    for _ in 0..count {
        let rows = c.u32("pattern rows")? as usize;
        if rows == 0 || rows > MAX_ROWS {
            return format_err(format!(
                "invalid LoomTrak Studio project pattern row count {rows}"
            ));
        }
        let mut pattern = Pattern::new(rows, channels);
        for row in 0..rows {
            for ch in 0..channels {
                let mask = c.u8("pattern cell mask")?;
                if mask & !0x7F != 0 {
                    return format_err("invalid LoomTrak Studio project cell mask");
                }
                let mut cell = Cell::default();
                if mask & 0x01 != 0 {
                    cell.note = c.u8("pattern cell note")?;
                    cell.instrument = c.u16("pattern cell instrument")?;
                    cell.volume = c.u8("pattern cell volume")?;
                    cell.effect = c.u8("pattern cell effect")?;
                    cell.param = c.u8("pattern cell parameter")?;
                }
                if mask & 0x02 != 0 {
                    cell.sid_freq = c.u16("pattern cell SID frequency")?;
                }
                if mask & 0x04 != 0 {
                    cell.sid_pw = c.u16("pattern cell SID pulse width")?;
                }
                if mask & 0x08 != 0 {
                    cell.sid_mod_freq = c.u16("pattern cell SID modulator frequency")?;
                }
                if mask & 0x10 != 0 {
                    cell.sid_ad = Some(c.u8("pattern cell SID attack/decay")?);
                }
                if mask & 0x20 != 0 {
                    cell.sid_sr = Some(c.u8("pattern cell SID sustain/release")?);
                }
                if mask & 0x40 != 0 {
                    cell.sid_ctrl = Some(c.u8("pattern cell SID control")?);
                }
                if cell.note > NOTE_OFF {
                    cell.note = 0;
                }
                if cell.instrument > MAX_INSTRUMENTS as u16 {
                    cell.instrument = 0;
                }
                pattern.set(row, ch, channels, cell);
            }
        }
        patterns.push(pattern);
    }
    c.finish("PATT")?;
    Ok(patterns)
}

fn parse_instruments(payload: &[u8]) -> Result<Vec<Instrument>> {
    let mut c = Cursor::new(payload);
    let count = c.u32("instrument count")? as usize;
    if count > MAX_INSTRUMENTS {
        return format_err("LoomTrak Studio project instrument count exceeds limit");
    }
    let mut instruments = Vec::with_capacity(count);
    for _ in 0..count {
        let mut ins = Instrument::default();
        ins.name = c.string("instrument")?;
        let sample_map = c.take(96, "instrument sample map")?;
        ins.sample_map.copy_from_slice(sample_map);
        ins.vol_env = read_envelope(&mut c, "volume envelope")?;
        ins.pan_env = read_envelope(&mut c, "pan envelope")?;
        let vib = c.take(4, "instrument vibrato")?;
        ins.vibrato = Vibrato {
            kind: vib[0],
            sweep: vib[1],
            depth: vib[2],
            rate: vib[3],
        };
        ins.fadeout = c.u16("instrument fadeout")?;
        match c.u8("SID patch flag")? {
            0 => {}
            1 => {
                let mut pos = c.pos;
                ins.sid = Some(crate::sid::decode_patch(c.data, &mut pos)?);
                c.pos = pos;
            }
            other => {
                return format_err(format!(
                    "invalid LoomTrak Studio project SID patch flag {other}"
                ))
            }
        }
        let sample_count = c.u32("sample count")? as usize;
        if sample_count > MAX_SAMPLES_PER_INSTRUMENT {
            return format_err("LoomTrak Studio project sample count exceeds limit");
        }
        for _ in 0..sample_count {
            let mut smp = Sample::default();
            smp.name = c.string("sample")?;
            smp.volume = c.u8("sample volume")?;
            smp.finetune = c.u8("sample finetune")? as i8;
            smp.panning = c.u8("sample panning")?;
            smp.rel_note = c.u8("sample relative note")? as i8;
            smp.loop_start = c.u32("sample loop start")?;
            smp.loop_length = c.u32("sample loop length")?;
            smp.loop_type = match c.u8("sample loop type")? {
                0 => LoopType::None,
                1 => LoopType::Forward,
                2 => LoopType::PingPong,
                _ => return format_err("invalid LoomTrak Studio project sample loop type"),
            };
            smp.bits = c.u8("sample bits")?;
            let pcm_channels = c.u8("sample channels")?;
            if !matches!(pcm_channels, 1 | 2) {
                return format_err("invalid LoomTrak Studio project sample channel count");
            }
            let frames = c.u32("sample frames")? as usize;
            let floats = frames.checked_mul(pcm_channels as usize).ok_or_else(|| {
                Ft2Error::Format("LoomTrak Studio project sample size overflow".into())
            })?;
            let byte_len = floats.checked_mul(4).ok_or_else(|| {
                Ft2Error::Format("LoomTrak Studio project sample size overflow".into())
            })?;
            if byte_len > c.remaining() {
                return format_err("truncated LoomTrak Studio project sample data");
            }
            let raw = c.take(byte_len, "sample data")?;
            let mut values = Vec::with_capacity(floats);
            for b in raw.as_chunks::<4>().0 {
                values.push(f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            }
            smp.data = if pcm_channels == 2 {
                Pcm::from_interleaved_stereo(values)
            } else {
                Pcm::from_vec(values)
            };
            match c.u8("sample recipe flag")? {
                0 => {}
                1 => {
                    let mut pos = c.pos;
                    let params = crate::synth::decode_sound_params(c.data, &mut pos)?;
                    c.pos = pos;
                    smp.generator = Some(Box::new(params));
                }
                other => {
                    return format_err(format!(
                        "invalid LoomTrak Studio project sample recipe flag {other}"
                    ))
                }
            }
            ins.samples.push(smp);
        }
        instruments.push(ins);
    }
    c.finish("INST")?;
    Ok(instruments)
}

fn parse_channel_groups(payload: &[u8]) -> Result<Vec<ChannelGroup>> {
    let mut c = Cursor::new(payload);
    let groups = read_group_records(&mut c, MAX_CHANNEL_GROUPS, "channel")?;
    c.finish("GRPS")?;
    Ok(groups
        .into_iter()
        .map(|(name, start, count, collapsed)| ChannelGroup {
            name,
            start,
            count,
            collapsed,
        })
        .collect())
}

fn parse_instrument_groups(payload: &[u8]) -> Result<Vec<InstrumentGroup>> {
    let mut c = Cursor::new(payload);
    let groups = read_group_records(&mut c, MAX_INSTRUMENT_GROUPS, "instrument")?;
    c.finish("IGRP")?;
    Ok(groups
        .into_iter()
        .map(|(name, start, count, collapsed)| InstrumentGroup {
            name,
            start,
            count,
            collapsed,
        })
        .collect())
}

fn parse_custom_scales(payload: &[u8]) -> Result<Vec<CustomScale>> {
    let mut c = Cursor::new(payload);
    let count = c.u32("custom scale count")? as usize;
    if count > MAX_CUSTOM_SCALES {
        return format_err("LoomTrak Studio project custom scale count exceeds limit");
    }
    let mut scales = Vec::with_capacity(count);
    for _ in 0..count {
        let name_len = c.u8("custom scale")? as usize;
        let name_bytes = c.take(name_len, "custom scale name")?;
        let name = String::from_utf8(name_bytes.to_vec())
            .map_err(|_| Ft2Error::Format("invalid custom scale name".into()))?;
        let mask = c.u16("custom scale mask")?;
        scales.push(CustomScale { name, mask }.sanitized());
    }
    c.finish("CSCL")?;
    Ok(scales)
}

fn parse_scale(payload: &[u8]) -> Result<(u8, u8, bool)> {
    let mut c = Cursor::new(payload);
    let root = c.u8("SCAL root")?;
    let scale = c.u8("SCAL scale")?;
    let flags = c.u8("SCAL flags")?;
    c.finish("SCAL")?;
    if root >= 12 || scale as usize >= JAM_SCALES.len() + MAX_CUSTOM_SCALES {
        return format_err("invalid LoomTrak Studio project SCAL values");
    }
    Ok((root, scale, flags & 1 != 0))
}

/// Read only the song name from a project's `HEAD` chunk without decoding
/// patterns, instruments or sample PCM (used for fast crash-recovery prompts).
pub fn peek_project_name(data: &[u8]) -> Result<String> {
    if !is_project_data(data) || data.len() < MAGIC.len() + 4 {
        return format_err("not a LoomTrak Studio project file");
    }
    let version = u32::from_le_bytes(
        data[MAGIC.len()..MAGIC.len() + 4]
            .try_into()
            .map_err(|_| Ft2Error::Format("truncated LoomTrak Studio project".into()))?,
    );
    if version != VERSION {
        return format_err(format!(
            "unsupported LoomTrak Studio project version {version}"
        ));
    }
    let mut pos = MAGIC.len() + 4;
    while pos + 8 <= data.len() {
        let tag = &data[pos..pos + 4];
        let len = u32::from_le_bytes(
            data[pos + 4..pos + 8]
                .try_into()
                .map_err(|_| Ft2Error::Format("truncated LoomTrak Studio project chunk".into()))?,
        ) as usize;
        let start = pos + 8;
        let end = start
            .checked_add(len)
            .filter(|&e| e <= data.len())
            .ok_or_else(|| Ft2Error::Format("truncated LoomTrak Studio project chunk".into()))?;
        if tag == b"HEAD" {
            let mut c = Cursor::new(&data[start..end]);
            return c.string("song");
        }
        pos = end;
    }
    format_err("LoomTrak Studio project has no HEAD chunk")
}

/// Parse a native `.ltstudio` project from bytes.
pub fn parse_project(data: &[u8]) -> Result<Module> {
    if !is_project_data(data) {
        return format_err("not a LoomTrak Studio project file");
    }
    let mut pos = MAGIC.len();
    let end_header = pos
        .checked_add(4)
        .filter(|&e| e <= data.len())
        .ok_or_else(|| Ft2Error::Format("truncated LoomTrak Studio project".into()))?;
    let version = u32::from_le_bytes(data[pos..end_header].try_into().unwrap());
    pos = end_header;
    if version != VERSION {
        return format_err(format!(
            "unsupported LoomTrak Studio project version {version} (expected {VERSION})"
        ));
    }

    let mut head: Option<&[u8]> = None;
    let mut patt: Option<&[u8]> = None;
    let mut inst: Option<&[u8]> = None;
    let mut grps: Option<&[u8]> = None;
    let mut igrp: Option<&[u8]> = None;
    let mut grds: Option<&[u8]> = None;
    let mut cscl: Option<&[u8]> = None;
    let mut scal: Option<&[u8]> = None;
    let mut mfx1: Option<&[u8]> = None;
    let mut mixr: Option<&[u8]> = None;
    let mut mixs: Option<&[u8]> = None;
    let mut envc: Option<&[u8]> = None;
    while pos < data.len() {
        if data.len() - pos < 8 {
            return format_err("unexpected trailing bytes in LoomTrak Studio project");
        }
        let tag: [u8; 4] = data[pos..pos + 4].try_into().unwrap();
        pos += 4;
        let len = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        let chunk_end = pos
            .checked_add(len)
            .filter(|&e| e <= data.len())
            .ok_or_else(|| Ft2Error::Format("truncated LoomTrak Studio project chunk".into()))?;
        let payload = &data[pos..chunk_end];
        pos = chunk_end;
        if tag == *b"HEAD" {
            set_once(&mut head, payload, "HEAD")?;
        } else if tag == *b"PATT" {
            set_once(&mut patt, payload, "PATT")?;
        } else if tag == *b"INST" {
            set_once(&mut inst, payload, "INST")?;
        } else if tag == *b"GRPS" {
            set_once(&mut grps, payload, "GRPS")?;
        } else if tag == *b"IGRP" {
            set_once(&mut igrp, payload, "IGRP")?;
        } else if tag == *b"GRDS" {
            set_once(&mut grds, payload, "GRDS")?;
        } else if tag == *b"CSCL" {
            set_once(&mut cscl, payload, "CSCL")?;
        } else if tag == *b"SCAL" {
            set_once(&mut scal, payload, "SCAL")?;
        } else if tag == *b"MFX1" {
            set_once(&mut mfx1, payload, "MFX1")?;
        } else if tag == *b"MIXR" {
            set_once(&mut mixr, payload, "MIXR")?;
        } else if tag == *b"MIXS" {
            set_once(&mut mixs, payload, "MIXS")?;
        } else if tag == *b"ENVC" {
            set_once(&mut envc, payload, "ENVC")?;
        } else {
            return format_err(format!(
                "unknown LoomTrak Studio project chunk '{}'",
                String::from_utf8_lossy(&tag)
            ));
        }
    }

    let head =
        head.ok_or_else(|| Ft2Error::Format("missing LoomTrak Studio project HEAD chunk".into()))?;
    let patt =
        patt.ok_or_else(|| Ft2Error::Format("missing LoomTrak Studio project PATT chunk".into()))?;
    let inst =
        inst.ok_or_else(|| Ft2Error::Format("missing LoomTrak Studio project INST chunk".into()))?;
    let mut module = parse_head(head)?;
    let channels = module.channels;
    module.patterns = parse_patterns(patt, channels)?;
    module.instruments = parse_instruments(inst)?;
    if let Some(payload) = grps {
        module.channel_groups = parse_channel_groups(payload)?;
    }
    if let Some(payload) = igrp {
        module.instrument_groups = parse_instrument_groups(payload)?;
    }
    if let Some(payload) = grds {
        let mut c = Cursor::new(payload);
        module.grids = read_grids(&mut c)?;
        c.finish("GRDS")?;
    }
    if let Some(payload) = cscl {
        module.custom_scales = parse_custom_scales(payload)?;
    }
    if let Some(payload) = scal {
        let (root, scale, lock) = parse_scale(payload)?;
        module.scale_root = root;
        module.scale = scale;
        module.scale_lock = lock;
    }
    if let Some(payload) = mfx1 {
        let mut cpos = 0;
        module.master_fx = crate::master_fx::decode_master_fx(payload, &mut cpos)?;
        if cpos != payload.len() {
            return format_err("LoomTrak Studio project MFX1 chunk length mismatch");
        }
    }
    if let Some(payload) = mixr {
        crate::routing::decode_routing(payload, &mut module)?;
    }
    if let Some(payload) = mixs {
        crate::mix_state::decode_mixer(payload, &mut module)?;
    }
    if let Some(payload) = envc {
        apply_envelope_curves(&mut module, payload)?;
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

/// Unique sibling temporary path next to `path` for atomic writes.
pub fn unique_sibling_temp_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "output".to_string());
    let n = TMP_FILE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    path.with_file_name(format!(".{name}.{}.{n}.{nanos}.part", std::process::id()))
}

fn sync_parent_dir(path: &Path) {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        if let Ok(dir) = fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
}

/// Atomically move a completed temporary file at `temp` over `path` on the
/// same filesystem. On Unix `rename(2)` already replaces regular files
/// atomically, so any failure is returned directly without moving `path`
/// aside. Windows fallback moves an existing destination aside only when
/// rename cannot replace it, and reports the backup path if rollback fails.
pub fn commit_atomic_rename(temp: &Path, path: &Path) -> std::io::Result<()> {
    match fs::rename(temp, path) {
        Ok(()) => {
            sync_parent_dir(path);
            Ok(())
        }
        #[cfg(not(windows))]
        Err(first) => Err(first),
        #[cfg(windows)]
        Err(first) => {
            if !path.is_file() {
                return Err(first);
            }
            let bak = temp.with_extension("bak");
            if fs::rename(path, &bak).is_err() {
                return Err(first);
            }
            if let Err(e) = fs::rename(temp, path) {
                let rollback = fs::rename(&bak, path);
                return match rollback {
                    Ok(()) => Err(e),
                    Err(rb) => Err(std::io::Error::new(
                        e.kind(),
                        format!(
                            "replace failed ({e}), rollback failed ({rb}); original left at {}",
                            bak.display()
                        ),
                    )),
                };
            }
            let _ = fs::remove_file(&bak);
            sync_parent_dir(path);
            Ok(())
        }
    }
}

/// Replace `path` with `bytes` without ever leaving a truncated or partial
/// file behind (a crash, full disk or power loss during a plain write would
/// destroy the previously saved song). The data goes to a temporary file next
/// to `path`, is flushed to disk, and then replaces `path` with a rename.
pub fn write_file_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if path.file_name().is_none() {
        return fs::write(path, bytes);
    }
    let temp = unique_sibling_temp_path(path);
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
    if let Err(e) = commit_atomic_rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    Ok(())
}

/// Like [`write_file_atomic`], but for secrets such as API keys and bridge
/// tokens: on Unix the temporary file is created with mode `0o600` before any
/// bytes are written, so the secret is never briefly readable under a
/// permissive umask, and the temporary file refuses to reuse an existing path
/// (`O_EXCL`) so a pre-created symlink cannot redirect the write.
pub fn write_file_atomic_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if path.file_name().is_none() {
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
    }
    let temp = unique_sibling_temp_path(path);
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
    if let Err(e) = commit_atomic_rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk_tags(bytes: &[u8]) -> Vec<String> {
        let mut pos = MAGIC.len() + 4;
        let mut tags = Vec::new();
        while pos + 8 <= bytes.len() {
            let tag = String::from_utf8_lossy(&bytes[pos..pos + 4]).into_owned();
            let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
            tags.push(tag);
            pos += 8 + len;
        }
        tags
    }

    fn has_chunk(bytes: &[u8], tag: &str) -> bool {
        chunk_tags(bytes).iter().any(|t| t == tag)
    }

    #[test]
    fn max_row_patterns_roundtrip_in_native_projects() {
        let mut m = Module::new(32);
        m.patterns[0] = Pattern::new(MAX_ROWS, 32);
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
        let bytes = encode_project(&m).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.patterns[0], m.patterns[0]);
    }

    #[test]
    fn long_unicode_names_end_at_a_character_boundary() {
        let mut m = Module::new(2);
        let name = format!("{}é", "a".repeat(MAX_NAME_BYTES - 1));
        m.name = name.clone();
        m.tracker = name.clone();
        m.instruments[0].name = name.clone();
        m.instruments[0].samples.push(Sample {
            name,
            ..Sample::default()
        });
        let loaded = parse_project(&encode_project(&m).unwrap()).unwrap();
        let expected = "a".repeat(MAX_NAME_BYTES - 1);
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
        assert!(has_chunk(&bytes, "GRPS"));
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
        assert!(has_chunk(&bytes, "IGRP"));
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
        assert!(has_chunk(&bytes, "GRDS"));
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
        assert!(has_chunk(&bytes, "GRDS"));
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
        assert!(has_chunk(&bytes, "GRDS"));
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
        assert!(has_chunk(&bytes, "GRDS"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.grids, multi.grids);
    }

    #[test]
    fn project_roundtrips_grid_notes_scale_and_sid_data_together() {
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
        // Partial SID cell: only sid_ctrl set, sid_ad/sid_sr left as None.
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
    fn project_roundtrips_every_native_cell_field() {
        let mut m = Module::new(2);
        m.patterns[0].rows = 2;
        m.patterns[0].cells = vec![Cell::default(); 2 * 2];
        let full = Cell {
            note: 49,
            instrument: 2,
            volume: 0x40,
            effect: FX_VOLUME_SLIDE,
            param: 0x0A,
            sid_freq: 0x1234,
            sid_pw: 0x0ABC,
            sid_mod_freq: 0x5678,
            sid_ad: Some(0x12),
            sid_sr: Some(0x34),
            sid_ctrl: Some(0x40),
        };
        let sid_only = Cell {
            sid_freq: 0xFFFF,
            sid_pw: 0x0111,
            ..Cell::default()
        };
        m.patterns[0].set(0, 0, 2, full);
        m.patterns[0].set(1, 1, 2, sid_only);
        let bytes = encode_project(&m).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.patterns[0].get(0, 0, 2), full);
        assert_eq!(loaded.patterns[0].get(1, 1, 2), sid_only);
        assert_eq!(loaded.patterns[0].get(0, 1, 2), Cell::default());
    }

    #[test]
    fn project_omits_optional_chunks_when_default() {
        let mut m = Module::new(4);
        m.name = "No Groups".into();
        let bytes = encode_project(&m).unwrap();
        assert_eq!(chunk_tags(&bytes), ["HEAD", "PATT", "INST"]);
        let loaded = parse_project(&bytes).unwrap();
        assert!(loaded.channel_groups.is_empty());
        assert!(loaded.instrument_groups.is_empty());
        assert!(loaded.grids.is_empty());
        assert_eq!(encode_project(&loaded).unwrap(), bytes);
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
        assert!(!has_chunk(&bytes, "SNDG"));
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
        assert!(has_chunk(&bytes, "CSCL"));
        assert!(has_chunk(&bytes, "SCAL"));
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
        assert!(has_chunk(&bytes, "SCAL"));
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
        let err = parse_project(&bytes).unwrap_err().to_string();
        assert!(err.contains("version"), "{err}");
    }

    #[test]
    fn project_rejects_legacy_versions() {
        for version in [2u32, 3, 4] {
            let mut bytes = encode_project(&Module::new(2)).unwrap();
            bytes[16..20].copy_from_slice(&version.to_le_bytes());
            let err = parse_project(&bytes).unwrap_err().to_string();
            assert!(
                err.contains(&format!(
                    "unsupported LoomTrak Studio project version {version}"
                )),
                "{err}"
            );
        }
    }

    #[test]
    fn project_roundtrips_dynamic_high_channel_count() {
        let mut m = Module::new(8);
        m.set_channels(40);
        m.channel_send_a[39] = 55;
        m.channel_duck[38] = crate::model::ChannelDucking {
            source: 39,
            depth: 70,
            release_ms: 200,
        };
        m.automation.push(crate::model::AutomationLane {
            channel: 37,
            param: crate::model::AutomationParam::Volume,
            points: vec![crate::model::AutomationPoint {
                row: 0,
                value: 80,
                curve: 0,
            }],
        });
        m.macros[0] = crate::model::Macro {
            value: 50,
            target: crate::model::MacroTarget {
                kind: crate::model::MacroTargetKind::ChannelFilter,
                index: 39,
            },
        };
        m.mixer.channel_volume[39] = 140;
        m.patterns[0].set(
            0,
            39,
            m.channels,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        let bytes = encode_project(&m).unwrap();
        let back = parse_project(&bytes).unwrap();
        assert_eq!(back.channels, 40);
        assert_eq!(back.channel_send_a.len(), 40);
        assert_eq!(back.channel_send_a[39], 55);
        assert_eq!(back.channel_duck[38].source, 39);
        assert_eq!(back.automation[0].channel, 37);
        assert_eq!(back.macros[0].target.index, 39);
        assert_eq!(back.mixer.channel_volume[39], 140);
        assert_eq!(back.patterns[0].get(0, 39, 40).note, 49);
    }

    #[test]
    fn project_roundtrips_max_pattern_instrument_and_row_caps() {
        assert_eq!(MAX_PATTERNS, 512);
        assert_eq!(MAX_ROWS, 512);
        assert_eq!(MAX_INSTRUMENTS, 255);
        let mut m = Module::new(2);
        m.instruments[MAX_INSTRUMENTS - 1].name = "Top Slot".into();
        m.patterns[0] = Pattern::new(MAX_ROWS, 2);
        m.patterns[0].set(
            MAX_ROWS - 1,
            1,
            2,
            Cell {
                note: 49,
                instrument: 255,
                volume: 0x30,
                effect: 0x0F,
                param: 6,
                ..Cell::default()
            },
        );
        while m.patterns.len() < MAX_PATTERNS {
            m.patterns.push(Pattern::new(1, 2));
        }
        m.orders = vec![0, (MAX_PATTERNS - 1) as u16];
        m.grids.push(GridDevice {
            name: "MAX".into(),
            base_channel: 0,
            columns: vec![255],
            notes: vec![49],
            scale_root: 0,
            scale: 0,
        });
        let bytes = encode_project(&m).unwrap();
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.patterns.len(), MAX_PATTERNS);
        assert_eq!(loaded.patterns[0].rows, MAX_ROWS);
        assert_eq!(loaded.patterns[0].get(MAX_ROWS - 1, 1, 2).instrument, 255);
        assert_eq!(loaded.instruments[MAX_INSTRUMENTS - 1].name, "Top Slot");
        assert_eq!(loaded.grids[0].columns, vec![255]);
        assert_eq!(loaded.orders, vec![0, (MAX_PATTERNS - 1) as u16]);
    }

    #[test]
    fn project_rejects_row_and_pattern_counts_above_caps() {
        let mut rows = Vec::new();
        rows.extend_from_slice(&1u32.to_le_bytes());
        rows.extend_from_slice(&((MAX_ROWS + 1) as u32).to_le_bytes());
        assert!(parse_patterns(&rows, 2).is_err());
        let mut pats = Vec::new();
        pats.extend_from_slice(&((MAX_PATTERNS + 1) as u32).to_le_bytes());
        assert!(parse_patterns(&pats, 2).is_err());
    }

    #[test]
    fn project_roundtrips_curved_envelopes_and_omits_linear_envc() {
        let mut m = Module::new(2);
        m.instruments[0].vol_env = Envelope {
            points: vec![(0, 64), (12, 32), (24, 0)],
            curves: vec![80, -45, 0],
            sustain: 1,
            loop_start: 0,
            loop_end: 2,
            flags: EnvelopeFlag::On as u8 | EnvelopeFlag::Sustain as u8,
        };
        m.instruments[0].pan_env = Envelope {
            points: vec![(0, 16), (18, 48)],
            curves: vec![-60, 0],
            sustain: 0,
            loop_start: 0,
            loop_end: 1,
            flags: EnvelopeFlag::On as u8,
        };
        let bytes = encode_project(&m).unwrap();
        assert!(has_chunk(&bytes, "ENVC"));
        let loaded = parse_project(&bytes).unwrap();
        let env = &loaded.instruments[0].vol_env;
        assert_eq!(env.points, m.instruments[0].vol_env.points);
        assert_eq!(env.curve_at(0), 80);
        assert_eq!(env.curve_at(1), -45);
        assert_eq!(env.curve_at(2), 0);
        let pan = &loaded.instruments[0].pan_env;
        assert_eq!(pan.points, m.instruments[0].pan_env.points);
        assert_eq!(pan.curve_at(0), -60);
        assert_eq!(pan.curve_at(1), 0);

        // Linear-only envelopes stay on the original chunk set (no ENVC).
        let linear = encode_project(&Module::new(2)).unwrap();
        assert!(!has_chunk(&linear, "ENVC"));
        let loaded_linear = parse_project(&linear).unwrap();
        assert!(loaded_linear.instruments[0].vol_env.curves.is_empty());
    }

    #[test]
    fn project_rejects_corrupt_chunks() {
        let bytes = encode_project(&Module::new(2)).unwrap();
        // Truncated chunk data.
        assert!(parse_project(&bytes[..bytes.len() - 1]).is_err());
        // Trailing garbage after the last chunk.
        let mut trailing = bytes.clone();
        trailing.extend_from_slice(&[1, 2, 3]);
        assert!(parse_project(&trailing).is_err());
        // Unknown chunk tag.
        let mut unknown = bytes.clone();
        unknown.extend_from_slice(b"NOPE");
        unknown.extend_from_slice(&0u32.to_le_bytes());
        assert!(parse_project(&unknown).is_err());
        // Duplicate mandatory chunk.
        let head_len = u32::from_le_bytes(bytes[24..28].try_into().unwrap()) as usize;
        let head_chunk = bytes[20..28 + head_len].to_vec();
        let mut duplicate = bytes.clone();
        duplicate.extend_from_slice(&head_chunk);
        assert!(parse_project(&duplicate).is_err());
        // Missing mandatory chunk.
        let mut missing = Vec::new();
        missing.extend_from_slice(&bytes[..20]);
        missing.extend_from_slice(&bytes[28 + head_len..]);
        assert!(parse_project(&missing).is_err());
    }

    #[test]
    fn project_preserves_stereo_pcm_losslessly() {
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
        let loaded = parse_project(&bytes).unwrap();
        let smp = &loaded.instruments[0].samples[0];
        assert!(smp.is_stereo());
        assert_eq!(smp.frames(), 3);
        assert_eq!(smp.data.stereo_slice().unwrap(), stereo.as_slice());
        assert_eq!(encode_project(&loaded).unwrap(), bytes);
    }

    #[test]
    fn project_preserves_long_mono_samples_exact() {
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
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.instruments[0].samples[0].frames(), frames);
        assert!(loaded.instruments[0].samples[0].data.is_mono());
        assert_eq!(loaded.instruments[0].samples[0].data.raw()[0], 0.2);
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
        assert!(has_chunk(&bytes, "GRDS"));
        assert!(has_chunk(&bytes, "SCAL"));
        let loaded = parse_project(&bytes).unwrap();
        assert_eq!(loaded.grids, m.grids);
        assert_eq!(
            (loaded.scale_root, loaded.scale, loaded.scale_lock),
            (2, 1, true)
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
            curves: Vec::new(),
            sustain: 1,
            loop_start: 0,
            loop_end: 2,
            flags: EnvelopeFlag::On as u8 | EnvelopeFlag::Sustain as u8,
        };
        m.instruments[1].pan_env = Envelope {
            points: vec![(0, 16), (16, 48)],
            curves: Vec::new(),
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
        for legacy in [
            "PATS", "PROF", "SIDI", "SIDA", "SIDM", "SIDR", "SNDG", "STRS", "STRL", "NAME", "FADE",
            "INSM",
        ] {
            assert!(
                !has_chunk(&bytes, legacy),
                "unexpected legacy chunk {legacy}"
            );
        }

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

    #[test]
    fn project_rejects_absurd_channel_counts_and_oversized_mixr() {
        let m = Module::new(4);
        let bytes = encode_project(&m).unwrap();
        let head_tag = bytes.windows(4).position(|w| w == b"HEAD").unwrap();
        let payload_start = head_tag + 8;
        let mut c = Cursor::new(&bytes[payload_start..]);
        let name_len = c.u32("song").unwrap() as usize;
        let tracker_start = payload_start + 4 + name_len;
        let mut tc = Cursor::new(&bytes[tracker_start..]);
        let tracker_len = tc.u32("tracker").unwrap() as usize;
        let ch_offset = tracker_start + 4 + tracker_len + 2;
        assert_eq!(
            u32::from_le_bytes(bytes[ch_offset..ch_offset + 4].try_into().unwrap()),
            4
        );

        for bad_ch in [0u32, MAX_CHANNELS as u32 + 1, 50_000_000, u32::MAX] {
            let mut tampered = bytes.clone();
            tampered[ch_offset..ch_offset + 4].copy_from_slice(&bad_ch.to_le_bytes());
            let res = parse_project(&tampered);
            assert!(res.is_err(), "channels={bad_ch} must be rejected cleanly");
        }

        // GRID column_count = u32::MAX in a tiny chunk must fail before allocating.
        let mut grds_payload = Vec::new();
        grds_payload.extend_from_slice(&1u32.to_le_bytes()); // count = 1
        grds_payload.extend_from_slice(&0u32.to_le_bytes()); // empty name
        grds_payload.extend_from_slice(&0u32.to_le_bytes()); // base_channel = 0
        grds_payload.extend_from_slice(&u32::MAX.to_le_bytes()); // absurd column_count
        assert!(read_grids(&mut Cursor::new(&grds_payload)).is_err());

        let mut mixr = Vec::new();
        mixr.push(1); // MIXR version
        mixr.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(crate::routing::decode_routing(&mixr, &mut Module::new(4)).is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_atomic_rename_failure_never_moves_existing_target_aside() {
        let dir = std::env::temp_dir().join(format!("loomtrak_unix_rename_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dest_dir = dir.join("existing_dir");
        fs::create_dir_all(&dest_dir).unwrap();
        fs::write(dest_dir.join("keep.txt"), b"keep").unwrap();
        let temp = dir.join("incoming.part");
        fs::write(&temp, b"new data").unwrap();

        let res = commit_atomic_rename(&temp, &dest_dir);
        assert!(res.is_err(), "rename over a non-empty dir must fail");
        assert!(
            dest_dir.is_dir(),
            "existing directory must not be moved aside"
        );
        assert_eq!(fs::read(dest_dir.join("keep.txt")).unwrap(), b"keep");
        // No stray .bak files created next to target.
        assert!(!dir.join("incoming.bak").exists());
        assert!(fs::read_dir(&dir).unwrap().count() <= 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn peek_project_name_reads_only_head_chunk() {
        let mut m = Module::new(4);
        m.name = "Crash Peek Song".to_string();
        m.instruments[0] = Instrument {
            name: "Smp".into(),
            samples: vec![Sample {
                data: Pcm::from_vec(vec![0.25f32; 65536]),
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        let full = encode_project(&m).unwrap();
        assert_eq!(peek_project_name(&full).unwrap(), "Crash Peek Song");

        // Header-only prefix containing just MAGIC+VERSION+HEAD is enough.
        let head_tag = full.windows(4).position(|w| w == b"HEAD").unwrap();
        let len = u32::from_le_bytes(full[head_tag + 4..head_tag + 8].try_into().unwrap()) as usize;
        let head_only = &full[..head_tag + 8 + len];
        assert_eq!(peek_project_name(head_only).unwrap(), "Crash Peek Song");
        assert!(peek_project_name(b"not a project").is_err());
    }
}
