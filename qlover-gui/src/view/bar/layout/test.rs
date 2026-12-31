use proptest::prelude::*;
use test_strategy::proptest;

use super::*;

/// Returns bars with contents of any size.
fn contents() -> impl Strategy<Value = Contents> {
    let sizes = (200.0..2000.0f32, 0.0..12.0f32, 0.0..80.0f32, 0.0..600.0f32);
    let others = (
        30.0..120.0f32,
        30.0..140.0f32,
        40.0..90.0f32,
        40.0..400.0f32,
    );
    (sizes, others, prop::bool::ANY).prop_map(|(sizes, others, is_missing)| {
        let (line, gap, start, profile) = sizes;
        let (output, settings, settings_name, connection) = others;
        Contents {
            line,
            gap,
            start,
            profile,
            output,
            settings,
            settings_name,
            connection,
            least_status: if is_missing { 76.0 } else { DOT_BUTTON },
        }
    })
}

/// Returns what the controls leave to the connection.
fn status_width(contents: &Contents, layout: &BarLayout) -> f32 {
    let gaps = 2.0 * contents.gap + layout.button_gap;
    let button = layout
        .layout_button
        .map_or(0.0, |width| width + layout.button_gap);
    let controls = contents.start + contents.output + contents.settings + button;
    contents.line - controls - layout.profile - gaps
}

/// Checks that the connection has the least that it needs, unless even the narrowest list of the
/// profiles leaves less.
#[proptest]
fn the_connection_keeps_its_least_width(#[strategy(contents())] contents: Contents) {
    let layout = contents.lay_out();
    let left = status_width(&contents, &layout);
    prop_assert!(layout.profile >= MIN_PROFILE);
    if layout.profile > MIN_PROFILE {
        prop_assert!(left >= contents.least_status - 0.01, "{left} {layout:?}");
    } else {
        prop_assert!(layout.layout_button.is_none() || left >= contents.least_status - 0.01);
    }
}

/// Checks that the button of the layout is wide enough to click, and only there if the name of the
/// profile keeps its room.
#[proptest]
fn the_button_of_the_layout_gives_way_to_the_profile(#[strategy(contents())] contents: Contents) {
    let layout = contents.lay_out();
    if let Some(width) = layout.layout_button {
        prop_assert!((LAYOUT_BUTTON..=DOT_BUTTON).contains(&width));
        let name = contents.profile.clamp(MIN_PROFILE, LIST_WIDTH);
        prop_assert!(layout.profile >= name - 0.01, "{name} {layout:?}");
    }
}

/// Checks that the settings keep their name as the line gets wider.
#[proptest]
fn a_wider_bar_still_names_the_settings(
    #[strategy(contents())] contents: Contents,
    #[strategy(0.0..500.0f32)] more: f32,
) {
    let wider = Contents {
        line: contents.line + more,
        ..contents
    };
    prop_assert!(!contents.lay_out().names_settings || wider.lay_out().names_settings);
}
