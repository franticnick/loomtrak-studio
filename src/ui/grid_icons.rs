//! Theme-tinted 16x10 two-layer pixel icon masks for the GRID SETUP cards.
//!
//! Icons store no RGB colors—only `.` (transparent), `b` (base mask), and
//! `a` (accent mask).

#[cfg(test)]
pub(crate) const GRID_ICON_W: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GridIcon {
    Record,
    Slice,
    LoomClassic,
    LoomDeepSub,
    LoomScream,
    LoomHardAcid,
    ChipClassic,
    ChipDance,
    ChipMelodic,
    C64ThreeVoice,
    DrumBoom,
    DrumPunch,
    DrumLofi,
    DrumElectro,
    DrumCrunch,
}

impl GridIcon {
    pub(crate) fn loom_featured(idx: usize) -> Self {
        match idx {
            0 => Self::LoomClassic,
            1 => Self::LoomDeepSub,
            2 => Self::LoomScream,
            _ => Self::LoomHardAcid,
        }
    }

    pub(crate) fn sid_kit(idx: usize) -> Self {
        match idx {
            0 => Self::ChipClassic,
            1 => Self::ChipDance,
            2 => Self::ChipMelodic,
            _ => Self::C64ThreeVoice,
        }
    }

    pub(crate) fn drum_kit(idx: usize) -> Self {
        match idx {
            0 => Self::DrumBoom,
            1 => Self::DrumPunch,
            2 => Self::DrumLofi,
            3 => Self::DrumElectro,
            _ => Self::DrumCrunch,
        }
    }

    pub(crate) fn frames(self) -> (&'static [&'static str; 10], &'static [&'static str; 10]) {
        match self {
            Self::Record => (
                &[
                    "..bb........bb..",
                    ".b...aaaaaa...b.",
                    "b...aaaaaaaa...b",
                    "b..aaaaaaaaaa..b",
                    "b..aaaaaaaaaa..b",
                    "b..aaaaaaaaaa..b",
                    "b..aaaaaaaaaa..b",
                    "b...aaaaaaaa...b",
                    ".b...aaaaaa...b.",
                    "..bb........bb..",
                ],
                &[
                    "bb............bb",
                    "b...aaaaaaaa...b",
                    "...aaaaaaaaaa...",
                    "..aaaaaaaaaaaa..",
                    "..aaaaaaaaaaaa..",
                    "..aaaaaaaaaaaa..",
                    "..aaaaaaaaaaaa..",
                    "...aaaaaaaaaa...",
                    "b...aaaaaaaa...b",
                    "bb............bb",
                ],
            ),
            Self::Slice => (
                &[
                    "....a......a....",
                    "..b.a..b...a.b..",
                    "..b.a..bb..a.b..",
                    ".bb.a.bbb..a.bb.",
                    "bbbbabbbbbbabbbb",
                    ".bb.a.bbb..a.bb.",
                    "..b.a..b...a.b..",
                    "..b.a......a.b..",
                    "....a......a....",
                    "...aaa....aaa...",
                ],
                &[
                    ".....a......a...",
                    "..b..a.b....ab..",
                    "..b..a.bb...ab..",
                    ".bb..abbb...abb.",
                    "bbbbbabbbbbbabbb",
                    ".bb..abbb...abb.",
                    "..b..a.b....ab..",
                    "..b..a......ab..",
                    ".....a......a...",
                    "....aaa....aaa..",
                ],
            ),
            Self::LoomClassic => (
                &[
                    "..........aa....",
                    ".........a..a...",
                    "aaaaaaaaa...a...",
                    ".............a..",
                    "..............a.",
                    "...b...b...b..aa",
                    "bbbbbbbbbbbbbbbb",
                    "...b...b...b...b",
                    "..bb..bb..bb..bb",
                    "................",
                ],
                &[
                    ".......aa.......",
                    "......a..a......",
                    "aaaaaa...a......",
                    "..........a.....",
                    "...........a....",
                    "...b...b...aaaaa",
                    "bbbbbbbbbbbbbbbb",
                    "...b...b...b...b",
                    "..bb..bb..bb..bb",
                    "................",
                ],
            ),
            Self::LoomDeepSub => (
                &[
                    "................",
                    "..aaaa..........",
                    ".aa..aa.........",
                    "aa....aa........",
                    "b......b..b..b.b",
                    "a......aa....aa.",
                    "........aa..aa..",
                    ".........aaaa...",
                    "................",
                    "..bbbbbbbbbbbb..",
                ],
                &[
                    "................",
                    "....aaaa........",
                    "...aa..aa.......",
                    "..aa....aa......",
                    "b.b....b..b..b.b",
                    "aa......aa....aa",
                    "a........aa..aa.",
                    "..........aaaa..",
                    "................",
                    ".bbbbbbbbbbbbbb.",
                ],
            ),
            Self::LoomScream => (
                &[
                    "......a......a..",
                    ".....aa.....aa..",
                    "....a.a....a.a..",
                    "...a..a...a..a..",
                    "..a...a..a...a..",
                    ".a....a.a....a..",
                    "a.....aa.....a..",
                    "b.....b......b..",
                    "...bb....bb...bb",
                    "................",
                ],
                &[
                    "....a......a....",
                    "...aa.....aa...a",
                    "..a.a....a.a..a.",
                    ".a..a...a..a.a..",
                    "a...a..a...aa...",
                    "....a.a....a...a",
                    "....aa.....a..a.",
                    "b...b......b..b.",
                    "..bb....bb...bb.",
                    "................",
                ],
            ),
            Self::LoomHardAcid => (
                &[
                    "....aaaa........",
                    "....a..a........",
                    "..aaa..aaa..aaa.",
                    "..a......a..a.a.",
                    "bba..bb..a..a.ab",
                    "a........a..a..a",
                    "a........aaaa..a",
                    "................",
                    ".bb..bb..bb..bb.",
                    "................",
                ],
                &[
                    "..aaaa..........",
                    "..a..a..aaaa....",
                    ".aa..aaaa..a..aa",
                    ".a.........a..a.",
                    "ba...bb....a..ab",
                    "a..........a..a.",
                    "a..........aaaa.",
                    "................",
                    "bb..bb..bb..bb..",
                    "................",
                ],
            ),
            Self::ChipClassic => (
                &[
                    ".aaaaa...aaaaa..",
                    ".a...a...a...a..",
                    ".a...a...a...a..",
                    ".a...a...a...a..",
                    "b....a...a...a.b",
                    ".....a...a...a..",
                    ".....aaaaa...aa.",
                    "................",
                    ".bbbbbbbbbbbbbb.",
                    "................",
                ],
                &[
                    "...aaaaa...aaaaa",
                    "...a...a...a...a",
                    "...a...a...a...a",
                    "...a...a...a...a",
                    "b..a...a...a...b",
                    "a..a...a...a....",
                    "aaaa...aaaaa....",
                    "................",
                    ".bbbbbbbbbbbbbb.",
                    "................",
                ],
            ),
            Self::ChipDance => (
                &[
                    "............aaaa",
                    "............a...",
                    "........aaaaa...",
                    "........a.......",
                    "....aaaaa.......",
                    "....a...b...b...",
                    "aaaaa...b...b...",
                    "a...b...b...b...",
                    "b...b...b...b...",
                    "bbbbbbbbbbbbbbbb",
                ],
                &[
                    "........aaaa....",
                    "........a...a...",
                    "....aaaaa...aaaa",
                    "....a...........",
                    "aaaaa...........",
                    "a...b...b...b...",
                    "b...b...b...b...",
                    "b...b...b...b...",
                    "b...b...b...b...",
                    "bbbbbbbbbbbbbbbb",
                ],
            ),
            Self::ChipMelodic => (
                &[
                    ".......a........",
                    "..b...aaa...b...",
                    ".bbb.a...a.bbb..",
                    "..b..a...a..b...",
                    ".....a...a......",
                    "....a.....a.....",
                    "...aa.....aa....",
                    "..aaaaaaaaaaa...",
                    "......bbb.......",
                    ".......b........",
                ],
                &[
                    ".......a........",
                    ".b....aaa....b..",
                    "bbb..a...a..bbb.",
                    ".b...a...a...b..",
                    ".....a...a......",
                    "....a.....a.....",
                    "...aa.....aa....",
                    "..aaaaaaaaaaa...",
                    ".....b.b.b......",
                    "......aaa.......",
                ],
            ),
            Self::C64ThreeVoice => (
                &[
                    "...b..b..b..b...",
                    "..bbbbbbbbbbbb..",
                    "..b..a........b.",
                    "..b..a..a.....b.",
                    "..b..a..a..a..b.",
                    "..b..a..a..a..b.",
                    "..b..a..a..a..b.",
                    "..bbbbbbbbbbbb..",
                    "...b..b..b..b...",
                    "................",
                ],
                &[
                    "...b..b..b..b...",
                    "..bbbbbbbbbbbb..",
                    "..b.....a..a..b.",
                    "..b..a..a..a..b.",
                    "..b..a..a..a..b.",
                    "..b..a..a..a..b.",
                    "..b..a..a..a..b.",
                    "..bbbbbbbbbbbb..",
                    "...b..b..b..b...",
                    "................",
                ],
            ),
            Self::DrumBoom => (
                &[
                    "....bbbbbbbb....",
                    "...b........b...",
                    "..b...aaaa...b..",
                    ".b...aa..aa...b.",
                    ".b..aa.bb.aa..b.",
                    ".b..aa.bb.aa..b.",
                    ".b...aa..aa...b.",
                    "..b...aaaa...b..",
                    "...b........b...",
                    "....bbbbbbbb....",
                ],
                &[
                    "...bbbbbbbbbb...",
                    "..b...aaaa...b..",
                    ".b...aa..aa...b.",
                    ".b..aa.bb.aa..b.",
                    "b..aa.bbbb.aa..b",
                    "b..aa.bbbb.aa..b",
                    ".b..aa.bb.aa..b.",
                    ".b...aa..aa...b.",
                    "..b...aaaa...b..",
                    "...bbbbbbbbbb...",
                ],
            ),
            Self::DrumPunch => (
                &[
                    "..a.............",
                    "..a.............",
                    "..aa............",
                    "..aa.a..........",
                    "..a.aa.a........",
                    "..a..a.aa.......",
                    "bba..a..aa..bbbb",
                    ".....a...aaaa...",
                    "..........b.....",
                    ".bbb..bbb..bbb..",
                ],
                &[
                    "....a...........",
                    "....a...........",
                    "....aa..........",
                    "....aa.a........",
                    "....a.aa.a......",
                    "....a..a.aa.....",
                    "bbbba..a..aa..bb",
                    ".......a...aaaa.",
                    "............b...",
                    ".bbb..bbb..bbb..",
                ],
            ),
            Self::DrumLofi => (
                &[
                    ".bbbbbbbbbbbbbb.",
                    "b..aa......aa..b",
                    "b.a..a....a..a.b",
                    "b.a..a.bb.a..a.b",
                    "b..aa......aa..b",
                    "b..............b",
                    "b...bbbbbbbb...b",
                    "b..b.b.bb.b.b..b",
                    ".bbbbbbbbbbbbbb.",
                    "................",
                ],
                &[
                    ".bbbbbbbbbbbbbb.",
                    "b..aa......aa..b",
                    "b.a.aa....a.aa.b",
                    "b.aa.a.bb.aa.a.b",
                    "b..aa......aa..b",
                    "b..............b",
                    "b...bbbbbbbb...b",
                    "b..b.b.bb.b.b..b",
                    ".bbbbbbbbbbbbbb.",
                    "................",
                ],
            ),
            Self::DrumElectro => (
                &[
                    "........aaaaa...",
                    ".......aaa......",
                    "......aaa.......",
                    ".....aaa........",
                    "....aaaaaaaaa...",
                    "........aaa.....",
                    ".......aaa......",
                    "......aaa.......",
                    ".....aa.........",
                    "....a...bbbbbb..",
                ],
                &[
                    ".........aaaaa..",
                    "........aaa.....",
                    ".......aaa......",
                    "......aaa.......",
                    ".....aaaaaaaaa..",
                    ".........aaa....",
                    "........aaa.....",
                    ".......aaa......",
                    "......aa........",
                    "..bb.a...bbbbb..",
                ],
            ),
            Self::DrumCrunch => (
                &[
                    "bbbbbbbbbbbbbbbb",
                    "..aaaaa.........",
                    ".aa...aa........",
                    ".a.....a........",
                    "a......aa......a",
                    "........a.....a.",
                    "........aa...aa.",
                    ".........aaaaa..",
                    "bbbbbbbbbbbbbbbb",
                    "................",
                ],
                &[
                    "bbbbbbbbbbbbbbbb",
                    ".aaaaaaa........",
                    ".a.....a........",
                    "aa.....aa.......",
                    "a.......a......a",
                    "........aa....aa",
                    ".........a....a.",
                    ".........aaaaaa.",
                    "bbbbbbbbbbbbbbbb",
                    "................",
                ],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_grid_icons_are_16x10_valid_masks() {
        let all = [
            GridIcon::Record,
            GridIcon::Slice,
            GridIcon::LoomClassic,
            GridIcon::LoomDeepSub,
            GridIcon::LoomScream,
            GridIcon::LoomHardAcid,
            GridIcon::ChipClassic,
            GridIcon::ChipDance,
            GridIcon::ChipMelodic,
            GridIcon::C64ThreeVoice,
            GridIcon::DrumBoom,
            GridIcon::DrumPunch,
            GridIcon::DrumLofi,
            GridIcon::DrumElectro,
            GridIcon::DrumCrunch,
        ];
        for icon in all {
            let (f1, f2) = icon.frames();
            for rows in [f1, f2] {
                for row in rows {
                    assert_eq!(
                        row.len(),
                        GRID_ICON_W as usize,
                        "bad width in {icon:?}: {row:?}"
                    );
                    assert!(
                        row.bytes().all(|b| matches!(b, b'.' | b'b' | b'a')),
                        "bad pixel char in {icon:?}: {row:?}"
                    );
                }
            }
        }
    }
}
