//! Help, tutorial, themes, global rendering and visual regressions.

use super::*;

#[test]
fn theme_presets_parse_cycle_and_map() {
    let all = Theme::all();
    assert_eq!(all.len(), 14);
    assert_eq!(all[0], Theme::ClassicVga);
    for (i, t) in all.iter().copied().enumerate() {
        assert_eq!(t.index(), i);
        assert_eq!(Theme::parse(t.slug()), Some(t));
        assert_eq!(t.next(), all[(i + 1) % all.len()]);
        assert_eq!(t.prev(), all[(i + all.len() - 1) % all.len()]);
        assert!(!t.name().is_empty());
        assert_eq!(t.is_default(), t == Theme::StudioSlate);
        if t != Theme::ClassicVga {
            let mapped = t.map_color(0x55AAAA);
            assert_ne!(mapped, 0x55AAAA, "{} should remap colours", t.slug());
            assert_eq!(mapped, t.map_color(0x55AAAA), "mapping must be stable");
            assert_ne!(mapped, 0, "{} mapped a colour to black", t.slug());
            assert_ne!(t.map_color(0x000044), 0x000044);
        }
    }
    for (alias, want) in [
        ("VGA", Theme::ClassicVga),
        ("classic", Theme::ClassicVga),
        ("green", Theme::GreenPhosphor),
        ("Amber Phosphor", Theme::AmberPhosphor),
        ("Cobalt", Theme::Cobalt),
        ("Royal Blue", Theme::RoyalBlue),
        ("Graphite Orange", Theme::GraphiteOrange),
        ("Steel Teal", Theme::SteelTeal),
        ("Lagoon", Theme::Lagoon),
        ("Paper Light", Theme::PaperLight),
        ("paper", Theme::PaperLight),
        ("light", Theme::PaperLight),
        ("Warm Concrete", Theme::WarmConcrete),
        ("concrete", Theme::WarmConcrete),
        ("Studio Slate", Theme::StudioSlate),
        ("slate", Theme::StudioSlate),
        ("Midnight Pulse", Theme::MidnightPulse),
        ("pulse", Theme::MidnightPulse),
        ("Nordic Mist", Theme::NordicMist),
        ("nordic", Theme::NordicMist),
    ] {
        assert_eq!(Theme::parse(alias), Some(want), "alias {alias}");
    }
    assert_eq!(Theme::parse("not-a-theme"), None);
    assert_eq!(Theme::ClassicVga.map_color(0x123456), 0x123456);
}
