//! Scales, custom scales, note spelling and scale-snapping helpers.

use super::*;

/// Scale intervals (semitones above the root) offered by Jam, Pattern, Song,
/// and the GRID note/scale picker. Indices `0..=5` are preserved for backward
/// compatibility with existing `.ltstudio` projects.
pub const JAM_SCALES: [(&str, &[i32]); 16] = [
    ("CHROMATIC", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
    ("MINOR", &[0, 2, 3, 5, 7, 8, 10]),
    ("MAJOR", &[0, 2, 4, 5, 7, 9, 11]),
    ("DORIAN", &[0, 2, 3, 5, 7, 9, 10]),
    ("PENTA MIN", &[0, 3, 5, 7, 10]),
    ("PENTA MAJ", &[0, 2, 4, 7, 9]),
    ("PHRYGIAN", &[0, 1, 3, 5, 7, 8, 10]),
    ("LYDIAN", &[0, 2, 4, 6, 7, 9, 11]),
    ("MIXOLYDIAN", &[0, 2, 4, 5, 7, 9, 10]),
    ("LOCRIAN", &[0, 1, 3, 5, 6, 8, 10]),
    ("HARM MIN", &[0, 2, 3, 5, 7, 8, 11]),
    ("MEL MIN", &[0, 2, 3, 5, 7, 9, 11]),
    ("BLUES", &[0, 3, 5, 6, 7, 10]),
    ("HIRAJOSHI", &[0, 2, 3, 7, 8]),
    ("WHOLE TONE", &[0, 2, 4, 6, 8, 10]),
    ("DIMINISHED", &[0, 2, 3, 5, 6, 8, 9, 11]),
];
pub const JAM_ROOT_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];
/// Compact scale labels for tight UI buttons.
pub const JAM_SCALE_SHORT: [&str; 16] = [
    "CHR", "MIN", "MAJ", "DOR", "P-MIN", "P-MAJ", "PHR", "LYD", "MIX", "LOC", "H-MIN", "M-MIN",
    "BLUES", "HIRA", "WHOLE", "DIM",
];

pub const MAX_CUSTOM_SCALES: usize = 16;
pub const MAX_SCALE_NAME_CHARS: usize = 12;

/// User-defined musical scale stored in `.ltstudio` projects (`CSCL` chunk).
/// `mask` bit `i` (0..=11) enables semitone `i` above the root; bit 0 (root) is
/// always kept set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomScale {
    pub name: String,
    pub mask: u16,
}

impl CustomScale {
    pub fn from_intervals(name: impl Into<String>, intervals: &[i32]) -> Self {
        Self {
            name: name.into(),
            mask: mask_from_intervals(intervals),
        }
        .sanitized()
    }

    pub fn sanitized(mut self) -> Self {
        self.name = self
            .name
            .trim()
            .chars()
            .take(MAX_SCALE_NAME_CHARS)
            .collect::<String>();
        if self.name.is_empty() {
            self.name = "CUSTOM".to_string();
        }
        self.mask = (self.mask & 0x0FFF) | 1;
        self
    }

    pub fn has_semitone(&self, semi: u8) -> bool {
        semi < 12 && (self.mask & (1u16 << semi)) != 0
    }

    pub fn toggle_semitone(&mut self, semi: u8) {
        if semi == 0 || semi >= 12 {
            self.mask |= 1;
            return;
        }
        self.mask ^= 1u16 << semi;
        self.mask = (self.mask & 0x0FFF) | 1;
    }

    pub fn note_count(&self) -> usize {
        (self.mask & 0x0FFF).count_ones() as usize
    }

    pub fn intervals(&self) -> Vec<i32> {
        mask_to_intervals(self.mask)
    }

    pub fn short_name(&self) -> String {
        let s: String = self
            .name
            .chars()
            .filter(|c| !c.is_whitespace())
            .take(5)
            .collect();
        if s.is_empty() {
            "CUST".to_string()
        } else {
            s.to_ascii_uppercase()
        }
    }
}

pub fn mask_from_intervals(intervals: &[i32]) -> u16 {
    let mut mask = 1u16;
    for &iv in intervals {
        let pc = iv.rem_euclid(12) as u8;
        mask |= 1u16 << pc;
    }
    mask
}

pub fn mask_to_intervals(mask: u16) -> Vec<i32> {
    let m = (mask & 0x0FFF) | 1;
    (0..12).filter(|&i| (m & (1u16 << i)) != 0).collect()
}

/// Snap an XM note byte (1..=96) to the nearest note of a scale described by
/// semitone bitmask `mask` rooted at `root` (0 = C). Ties prefer the lower note.
pub fn snap_note_to_mask(note: u8, root: u8, mask: u16) -> u8 {
    if note == 0 || note >= NOTE_OFF {
        return note;
    }
    let m = (mask & 0x0FFF) | 1;
    if m == 0x0FFF {
        return note;
    }
    let pc = (note as i32 - 1).rem_euclid(12);
    let root = (root % 12) as i32;
    for d in 0..=6 {
        let deltas: &[i32] = if d == 0 { &[0] } else { &[-d, d] };
        for &delta in deltas {
            let npc = (pc + delta).rem_euclid(12);
            let rel = (npc - root).rem_euclid(12) as u8;
            if (m & (1u16 << rel)) != 0 {
                let new_note = note as i32 + delta;
                if (1..=96).contains(&new_note) {
                    return new_note as u8;
                }
            }
        }
    }
    note
}

/// Notes (1..=96) of a semitone-mask scale in the two octaves starting at C-`octave`.
pub fn scale_notes_in_two_octaves_mask(root: u8, mask: u16, octave: u8) -> Vec<u8> {
    let octave = octave.min(6);
    let start = 1 + octave as i32 * 12;
    let end = (start + 24).min(97);
    let m = (mask & 0x0FFF) | 1;
    let root = (root % 12) as i32;
    (start..end)
        .filter_map(|n| {
            let pc = (n - 1).rem_euclid(12);
            let rel = (pc - root).rem_euclid(12) as u8;
            ((m & (1u16 << rel)) != 0).then_some(n as u8)
        })
        .collect()
}

/// Check whether a note byte belongs to a semitone-mask scale rooted at `root`.
pub fn note_in_scale_mask(note: u8, root: u8, mask: u16) -> bool {
    if note == 0 || note >= NOTE_OFF {
        return false;
    }
    let m = (mask & 0x0FFF) | 1;
    let pc = (note as i32 - 1).rem_euclid(12);
    let root = (root % 12) as i32;
    let rel = (pc - root).rem_euclid(12) as u8;
    (m & (1u16 << rel)) != 0
}

/// Move an XM note byte (1..=96) by `steps` scale degrees in the direction of
/// the sign: positive steps up to the next scale note, negative down to the
/// previous one. A note already outside the scale snaps to the first scale note
/// in that direction. Returns `None` when the move would leave 1..=96.
pub fn transpose_note_in_scale_mask(note: u8, steps: i32, root: u8, mask: u16) -> Option<u8> {
    if !(1..=96).contains(&note) {
        return None;
    }
    if steps == 0 {
        return Some(note);
    }
    let dir = steps.signum();
    let mut cur = note as i32;
    for _ in 0..steps.abs() {
        let mut next = cur + dir;
        loop {
            if !(1..=96).contains(&next) {
                return None;
            }
            if note_in_scale_mask(next as u8, root, mask) {
                break;
            }
            next += dir;
        }
        cur = next;
    }
    Some(cur as u8)
}

/// Snap an XM note byte (1..=96) to the nearest note of a built-in scale rooted at
/// `root` (0 = C). Ties prefer the lower note; out-of-range notes are skipped.
pub fn snap_note_to_scale(note: u8, root: u8, scale_idx: usize) -> u8 {
    let (_, intervals) = JAM_SCALES[scale_idx % JAM_SCALES.len()];
    snap_note_to_mask(note, root, mask_from_intervals(intervals))
}

/// Notes (1..=96) of a built-in scale in the two octaves starting at C-`octave`.
/// The octave is clamped so the range stays inside the XM note range.
pub fn scale_notes_in_two_octaves(root: u8, scale_idx: usize, octave: u8) -> Vec<u8> {
    let (_, intervals) = JAM_SCALES[scale_idx % JAM_SCALES.len()];
    scale_notes_in_two_octaves_mask(root, mask_from_intervals(intervals), octave)
}

/// Check whether a note byte belongs to a built-in scale rooted at `root`.
pub fn note_in_scale(note: u8, root: u8, scale_idx: usize) -> bool {
    let (_, intervals) = JAM_SCALES[scale_idx % JAM_SCALES.len()];
    note_in_scale_mask(note, root, mask_from_intervals(intervals))
}

/// Render a pattern note byte (`0` = empty, `1..=96` = C-0..B-7, `97` = off).
pub fn note_to_string(note: u8) -> String {
    match note {
        0 => "...".to_string(),
        NOTE_OFF => "OFF".to_string(),
        1..=96 => {
            let n = note - 1;
            let names = ['C', 'C', 'D', 'D', 'E', 'F', 'F', 'G', 'G', 'A', 'A', 'B'];
            let sharps = [
                false, true, false, true, false, false, true, false, true, false, true, false,
            ];
            let semi = (n % 12) as usize;
            let octave = n / 12;
            if sharps[semi] {
                format!("{}-{}", names[semi], octave).replace('-', "#")
            } else {
                format!("{}-{}", names[semi], octave)
            }
        }
        _ => "???".to_string(),
    }
}

/// Text label for the note column, always exactly three characters.
pub fn note_label(note: u8) -> [char; 3] {
    let s = note_to_string(note);
    let mut out = [' '; 3];
    for (i, c) in s.chars().take(3).enumerate() {
        out[i] = c;
    }
    out
}

/// Convert an internal XM note (0 = C-0 ... 95 = B-7) to its MIDI-style and
/// frequency information; returns the semitone index relative to C-4 (=0).
pub fn note_semitone_offset(note: u8) -> i32 {
    if note == 0 || note > 96 {
        0
    } else {
        note as i32 - 1 - 48
    }
}

/// Shortest signed semitone interval from `from_pc` to `to_pc` (`-5..=+6`),
/// so e.g. `C -> A` transposes `-3 st` instead of jumping `+9 st`.
#[inline]
pub fn shortest_semitone_delta(from_pc: u8, to_pc: u8) -> i32 {
    let raw = (to_pc as i32 - from_pc as i32).rem_euclid(12);
    if raw > 6 {
        raw - 12
    } else {
        raw
    }
}

/// Transform mode for fitting existing pattern notes to a target root/scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitScaleMode {
    Transpose,
    Snap,
    TransposeAndSnap,
}

/// Summary statistics returned by `preview_fit_to_scale` before committing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FitScalePreview {
    pub delta_semitones: i32,
    pub changed_notes: usize,
    pub unchanged_notes: usize,
    pub skipped_channels: usize,
    pub touched_patterns: usize,
}

/// Heuristic drum/unpitched channel detector used to pre-select safe skip defaults:
/// skips channels owned by non-acid, non-SID multi-column sample grids (drum/slice kits).
pub fn is_likely_drum_channel(module: &crate::model::Module, ch: usize) -> bool {
    for grid in &module.grids {
        if grid.columns.len() >= 2
            && ch >= grid.base_channel
            && ch < grid.base_channel + grid.columns.len()
        {
            let col = ch - grid.base_channel;
            if let Some(&ins_num) = grid.columns.get(col) {
                if let Some(ins) = module.instruments.get(ins_num.saturating_sub(1) as usize) {
                    let is_acid = ins.samples.iter().any(|s| {
                        s.generator
                            .as_deref()
                            .is_some_and(|g| g.model == crate::synth::SoundModel::Acid)
                    });
                    let is_sid = ins.sid.is_some()
                        || ins.samples.iter().any(|s| {
                            s.generator
                                .as_deref()
                                .is_some_and(|g| g.model == crate::synth::SoundModel::Sid)
                        });
                    if !is_acid && !is_sid {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Compute the transformed note for one cell under `mode`.
#[inline]
pub fn transform_note_for_scale(
    note: u8,
    delta_semitones: i32,
    to_root: u8,
    to_mask: u16,
    mode: FitScaleMode,
) -> u8 {
    if note == 0 || note >= NOTE_OFF {
        return note;
    }
    let shifted = match mode {
        FitScaleMode::Snap => note,
        FitScaleMode::Transpose | FitScaleMode::TransposeAndSnap => {
            (note as i32 + delta_semitones).clamp(1, 96) as u8
        }
    };
    match mode {
        FitScaleMode::Transpose => shifted,
        FitScaleMode::Snap | FitScaleMode::TransposeAndSnap => {
            snap_note_to_mask(shifted, to_root, to_mask)
        }
    }
}

/// Preview how many notes and patterns change when fitting `module` to `(to_root, to_mask)`.
pub fn preview_fit_to_scale(
    module: &crate::model::Module,
    from_root: u8,
    to_root: u8,
    to_mask: u16,
    mode: FitScaleMode,
    current_pat_only: Option<usize>,
    skip_channels: &[bool],
) -> FitScalePreview {
    let delta = shortest_semitone_delta(from_root, to_root);
    let ch_count = module.channels.max(1);
    let skipped_channels = (0..ch_count)
        .filter(|&c| skip_channels.get(c).copied().unwrap_or(false))
        .count();
    let mut changed_notes = 0usize;
    let mut unchanged_notes = 0usize;
    let mut touched_patterns = 0usize;

    for (pi, pat) in module.patterns.iter().enumerate() {
        if let Some(only) = current_pat_only {
            if pi != only {
                continue;
            }
        }
        let mut pat_changed = false;
        for r in 0..pat.rows {
            for ch in 0..ch_count {
                if skip_channels.get(ch).copied().unwrap_or(false) {
                    continue;
                }
                let cell = pat.get(r, ch, ch_count);
                if cell.note == 0 || cell.note >= NOTE_OFF {
                    continue;
                }
                let next = transform_note_for_scale(cell.note, delta, to_root, to_mask, mode);
                if next != cell.note {
                    changed_notes += 1;
                    pat_changed = true;
                } else {
                    unchanged_notes += 1;
                }
            }
        }
        if pat_changed {
            touched_patterns += 1;
        }
    }
    FitScalePreview {
        delta_semitones: delta,
        changed_notes,
        unchanged_notes,
        skipped_channels,
        touched_patterns,
    }
}

/// Apply the scale/root fit directly to `module.patterns` (caller records 1 undo snapshot).
pub fn apply_fit_to_scale(
    module: &mut crate::model::Module,
    from_root: u8,
    to_root: u8,
    to_mask: u16,
    mode: FitScaleMode,
    current_pat_only: Option<usize>,
    skip_channels: &[bool],
) -> usize {
    let delta = shortest_semitone_delta(from_root, to_root);
    let ch_count = module.channels.max(1);
    let mut changed_notes = 0usize;
    for (pi, pat) in module.patterns.iter_mut().enumerate() {
        if let Some(only) = current_pat_only {
            if pi != only {
                continue;
            }
        }
        let rows = pat.rows;
        for r in 0..rows {
            for ch in 0..ch_count {
                if skip_channels.get(ch).copied().unwrap_or(false) {
                    continue;
                }
                if let Some(cell) = pat.get_mut(r, ch, ch_count) {
                    if cell.note == 0 || cell.note >= NOTE_OFF {
                        continue;
                    }
                    let next = transform_note_for_scale(cell.note, delta, to_root, to_mask, mode);
                    if next != cell.note {
                        cell.note = next;
                        changed_notes += 1;
                    }
                }
            }
        }
    }
    if changed_notes > 0 {
        module.modified = true;
    }
    changed_notes
}

#[cfg(test)]
mod fit_scale_tests {
    use super::*;

    #[test]
    fn shortest_delta_avoids_octave_jumps() {
        assert_eq!(shortest_semitone_delta(0, 9), -3); // C -> A
        assert_eq!(shortest_semitone_delta(9, 0), 3); // A -> C
        assert_eq!(shortest_semitone_delta(0, 6), 6); // C -> F#
        assert_eq!(shortest_semitone_delta(4, 4), 0); // E -> E
    }

    #[test]
    fn transform_note_skips_note_off_and_snaps_accurately() {
        assert_eq!(
            transform_note_for_scale(0, -3, 9, 0b101011010101, FitScaleMode::TransposeAndSnap),
            0
        );
        assert_eq!(
            transform_note_for_scale(
                NOTE_OFF,
                -3,
                9,
                0b101011010101,
                FitScaleMode::TransposeAndSnap
            ),
            NOTE_OFF
        );
        // C-4 (49) shifted -3 = A-3 (46), which is root of A minor -> unchanged after snap.
        assert_eq!(
            transform_note_for_scale(49, -3, 9, 0b010110101101, FitScaleMode::TransposeAndSnap),
            46
        );
    }
}
