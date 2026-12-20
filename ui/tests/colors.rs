//! Phase J: OKLCH, mixing in OKLab, `contrast_color` and WCAG contrast,
//! against reference values (CSS Color 4's examples, culori, WCAG 2).

use craft_ui::style::{Color, Rgba, contrast_color, oklch, rgb};
use craft_ui::theme::{ColorToken, Theme};

fn close(a: Rgba, hex: u32) -> bool {
    let b = rgb(hex);
    [(a.r, b.r), (a.g, b.g), (a.b, b.b)].iter().all(|(x, y)| (x - y).abs() <= 1.5 / 255.0)
}

#[test]
fn oklch_matches_reference_colors() {
    // CSS Color 4 / culori: the sRGB primaries and white in OKLCH.
    assert!(close(oklch(0.627_955, 0.257_683, 29.233_885), 0xff0000), "{:?}", oklch(0.627_955, 0.257_683, 29.233_885).hex());
    assert!(close(oklch(0.866_440, 0.294_827, 142.495_340), 0x00ff00));
    assert!(close(oklch(0.452_014, 0.313_214, 264.052_021), 0x0000ff));
    assert!(close(oklch(1.0, 0.0, 0.0), 0xffffff));
    assert!(close(oklch(0.0, 0.0, 0.0), 0x000000));
}

#[test]
fn rgb_round_trips_through_oklch() {
    for hex in [0x3b82f6, 0x10b981, 0xef4444, 0x777777, 0x171717, 0xfafafa, 0xeab308] {
        let back = rgb(hex).to_oklch().to_rgba();
        assert!(close(back, hex), "{hex:06x} came back as {}", back.hex());
    }
}

#[test]
fn out_of_gamut_keeps_lightness_and_hue() {
    // Far more chroma than sRGB holds at this hue.
    let mapped = oklch(0.7, 0.5, 200.0);
    let back = mapped.to_oklch();
    assert!((back.l - 0.7).abs() < 0.01, "lightness {}", back.l);
    assert!((back.h - 200.0).abs() < 2.0, "hue {}", back.h);
    assert!(back.c < 0.5 && back.c > 0.05, "chroma reduced to fit: {}", back.c);
    for v in [mapped.r, mapped.g, mapped.b] { assert!((0.0..=1.0).contains(&v)); }
}

#[test]
fn mixing_is_in_oklab_with_premultiplied_alpha() {
    // Halfway between black and white in OKLab is lightness 0.5, which is
    // darker than sRGB's #808080 (#636363 in culori).
    let mid = rgb(0x000000).mix(rgb(0xffffff), 0.5);
    assert!(close(mid, 0x636363), "{}", mid.hex());
    assert!(close(rgb(0xff0000).mix(rgb(0x0000ff), 0.0), 0xff0000));
    assert!(close(rgb(0xff0000).mix(rgb(0x0000ff), 1.0), 0x0000ff));
    // A transparent end lends alpha, not its color.
    let faded = rgb(0xff0000).mix(Rgba::TRANSPARENT, 0.5);
    assert!(close(faded, 0xff0000) && (faded.a - 0.5).abs() < 1e-3, "{faded:?}");
}

#[test]
fn wcag_contrast_ratios() {
    assert!((Rgba::WHITE.contrast_ratio(Rgba::BLACK) - 21.0).abs() < 0.01);
    assert!((rgb(0x777777).contrast_ratio(Rgba::WHITE) - 4.48).abs() < 0.01);
    assert!((rgb(0x767676).contrast_ratio(Rgba::WHITE) - 4.54).abs() < 0.01);
    assert_eq!(Rgba::WHITE.contrast_ratio(Rgba::WHITE), 1.0);
}

#[test]
fn contrast_color_picks_white_or_black_and_follows_tokens() {
    let theme = Theme::light();
    assert_eq!(contrast_color(rgb(0x1e3a8a)).resolve(&theme), Rgba::WHITE);
    assert_eq!(contrast_color(rgb(0xfde68a)).resolve(&theme), Rgba::BLACK);
    // On a token: right in both themes.
    let on_background = contrast_color(Color::Token(ColorToken::Background, 1.0));
    assert_eq!(on_background.resolve(&Theme::light()), Rgba::BLACK);
    assert_eq!(on_background.resolve(&Theme::dark()), Rgba::WHITE);
    // A mix of tokens resolves per theme too.
    let tint = Color::Token(ColorToken::Primary, 1.0).mix(Color::Token(ColorToken::Background, 1.0), 0.8);
    assert_ne!(tint.resolve(&Theme::light()), tint.resolve(&Theme::dark()));
}

/// Every fill token and its foreground meet WCAG AA in both themes, so
/// buttons, tags and badges of any variant read.
#[test]
fn token_pairs_meet_aa_in_both_themes() {
    let pairs = [
        (ColorToken::Primary, ColorToken::PrimaryForeground),
        (ColorToken::Secondary, ColorToken::SecondaryForeground),
        (ColorToken::Danger, ColorToken::DangerForeground),
        (ColorToken::Info, ColorToken::InfoForeground),
        (ColorToken::Success, ColorToken::SuccessForeground),
        (ColorToken::Warning, ColorToken::WarningForeground),
        (ColorToken::Muted, ColorToken::MutedForeground),
        (ColorToken::Background, ColorToken::MutedForeground),
        (ColorToken::Background, ColorToken::Foreground),
        (ColorToken::Background, ColorToken::Danger),
        (ColorToken::Background, ColorToken::Success),
    ];
    for (name, theme) in [("light", Theme::light()), ("dark", Theme::dark())] {
        for (bg, fg) in pairs {
            let ratio = theme.color(fg).contrast_ratio(theme.color(bg));
            assert!(ratio >= 4.5, "{name}: {fg:?} on {bg:?} is {ratio:.2}");
        }
    }
}

#[test]
fn a_translucent_accent_uses_the_color_seen_on_the_theme_background() {
    use ColorToken::*;
    let accent = rgb(0xffff00).with_alpha(0.05);
    for base in [Theme::light(), Theme::dark(), Theme::wireframe()] {
        let theme = base.with_accent(accent);
        let background = theme.color(Background);
        assert_eq!(theme.color(Primary), accent.over(background));
        assert_eq!(theme.color(SidebarPrimary), theme.color(Primary));
        for fill in [Primary, PrimaryHover, PrimaryActive] {
            assert!(theme.color(PrimaryForeground).contrast_ratio(theme.color(fill)) >= 4.5);
        }
        assert!(theme.color(Ring).contrast_ratio(background) >= 3.0);
    }
}

#[test]
fn keyboard_focus_rings_contrast_with_the_theme_surfaces() {
    use ColorToken::*;
    for base in [Theme::light(), Theme::dark(), Theme::wireframe()] {
        for theme in [base.clone(), base.with_accent(base.color(Background)), base.with_accent(rgb(0xeab308))] {
            for token in [Background, Muted, Popover, Sidebar] {
                let surface = theme.color(token).over(theme.color(Background));
                let ratio = theme.color(Ring).contrast_ratio(surface);
                assert!(ratio >= 3.0, "{}: focus ring on {token:?} is {ratio:.2}:1", theme.name);
            }
        }
    }
}
