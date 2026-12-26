// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Whether the window can be reached on the screens that exist now. The place of the last run may be on a screen that
//! is unplugged or that has a smaller resolution today; the system does not move a new window out of such a place.
//!
//! Everything here is in physical pixels of the whole desktop, as the system reports them, so no zoom or scale
//! is involved. A second screen to the left of or above the main one has a negative origin.

/// A rectangle on the desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

/// How many pixels of the title bar, from side to side, have to be on a screen for the window to be grabbed.
pub const REACH: i32 = 100;
/// Height of the strip at the top of the window that is checked, and how much of it has to be on a screen.
const BAR: (i32, i32) = (32, 16);

impl Area {
    /// An area from what the system reports; a size beyond what fits is cut.
    #[must_use]
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width: i32::try_from(width).unwrap_or(i32::MAX),
            height: i32::try_from(height).unwrap_or(i32::MAX),
        }
    }

    /// Width and height of the part both areas share, zero when they only touch or are apart.
    fn shared(self, other: Self) -> (i32, i32) {
        let across = |a: i32, a_len: i32, b: i32, b_len: i32| {
            let end = a.saturating_add(a_len).min(b.saturating_add(b_len));
            end.saturating_sub(a.max(b)).max(0)
        };
        (
            across(self.x, self.width, other.x, other.width),
            across(self.y, self.height, other.y, other.height),
        )
    }

    fn centre(self) -> (i64, i64) {
        (
            i64::from(self.x) + i64::from(self.width) / 2,
            i64::from(self.y) + i64::from(self.height) / 2,
        )
    }
}

/// Can the player grab the window on one of the `screens`? True when enough of its title bar is on a screen.
#[must_use]
pub fn reachable(window: Area, screens: &[Area]) -> bool {
    let bar = Area {
        height: window.height.min(BAR.0),
        ..window
    };
    let (need_wide, need_high) = (REACH.min(window.width), BAR.1.min(bar.height));
    screens.iter().any(|screen| {
        let (wide, high) = bar.shared(*screen);
        wide >= need_wide && high >= need_high
    })
}

/// Where to put a window that cannot be reached: centred on the screen nearest to it, or at the corner of that
/// screen when the window is larger than the screen. Nothing when there is no screen.
#[must_use]
pub fn rescue(window: Area, screens: &[Area]) -> Option<(i32, i32)> {
    let (cx, cy) = window.centre();
    let screen = screens.iter().min_by_key(|s| {
        let (sx, sy) = s.centre();
        (sx - cx)
            .saturating_pow(2)
            .saturating_add((sy - cy).saturating_pow(2))
    })?;
    let spare = |room: i32, used: i32| (room.saturating_sub(used) / 2).max(0);
    Some((
        screen.x.saturating_add(spare(screen.width, window.width)),
        screen.y.saturating_add(spare(screen.height, window.height)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: Area = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };
    const LEFT: Area = Area {
        x: -1920,
        y: -200,
        width: 1920,
        height: 1080,
    };

    fn window(x: i32, y: i32) -> Area {
        Area {
            x,
            y,
            width: 460,
            height: 800,
        }
    }

    #[test]
    fn a_window_on_a_screen_is_reachable_and_one_beyond_all_screens_is_not() {
        assert!(reachable(window(100, 100), &[MAIN]));
        // The case that was found: a place kept on a second screen that is gone.
        assert!(!reachable(window(7000, 100), &[MAIN]));
        assert!(!reachable(window(-1500, 100), &[MAIN]));
        assert!(reachable(window(-1500, 100), &[MAIN, LEFT]));
        assert!(!reachable(window(100, 100), &[]));
    }

    #[test]
    fn only_a_sliver_at_the_edge_is_not_enough_but_a_title_bar_to_grab_is() {
        // 99 pixels of the bar on the screen: not enough, 100: enough.
        assert!(!reachable(window(1920 - 99, 100), &[MAIN]));
        assert!(reachable(window(1920 - 100, 100), &[MAIN]));
        assert!(!reachable(window(-460 + 99, 100), &[MAIN]));
        assert!(reachable(window(-460 + 100, 100), &[MAIN]));
        // Mostly below the screen: the body is there but the title bar is not.
        assert!(!reachable(window(100, 1080 - 15), &[MAIN]));
        assert!(reachable(window(100, 1080 - 16), &[MAIN]));
        // Above the screen: the body hangs into it, the bar does not.
        assert!(!reachable(window(100, -600), &[MAIN]));
        // A window that is already a little above the top edge can still be grabbed.
        assert!(reachable(window(100, -8), &[MAIN]));
    }

    #[test]
    fn a_window_narrower_than_the_reach_is_judged_by_its_own_width() {
        let small = Area {
            x: 10,
            y: 10,
            width: 60,
            height: 20,
        };
        assert!(reachable(small, &[MAIN]));
        assert!(!reachable(Area { x: 5000, ..small }, &[MAIN]));
    }

    #[test]
    fn a_window_that_cannot_be_reached_goes_to_the_nearest_screen_centre() {
        assert_eq!(rescue(window(7000, 100), &[MAIN]), Some((730, 140)));
        // With two screens the one it was nearest to is taken.
        assert_eq!(
            rescue(window(-6000, 100), &[MAIN, LEFT]),
            Some((-1920 + 730, -200 + 140))
        );
        assert_eq!(
            rescue(window(7000, 100), &[LEFT, MAIN]),
            Some((730, 140)),
            "the order of the screens does not matter"
        );
        assert_eq!(rescue(window(7000, 100), &[]), None);
    }

    #[test]
    fn a_window_larger_than_the_screen_goes_to_its_corner_and_the_result_is_reachable() {
        let small_screen = Area {
            x: 0,
            y: 0,
            width: 1024,
            height: 600,
        };
        let spot = rescue(window(7000, 100), &[small_screen]).unwrap();
        assert_eq!(spot, (282, 0));
        let huge = Area {
            width: 3000,
            height: 2000,
            ..window(9000, 0)
        };
        assert_eq!(rescue(huge, &[small_screen]), Some((0, 0)));
        for (screens, at) in [
            (vec![MAIN], rescue(window(7000, 100), &[MAIN]).unwrap()),
            (vec![small_screen], spot),
            (
                vec![MAIN, LEFT],
                rescue(window(-9000, 0), &[MAIN, LEFT]).unwrap(),
            ),
        ] {
            assert!(reachable(window(at.0, at.1), &screens), "{at:?}");
        }
    }

    #[test]
    fn extreme_values_do_not_overflow() {
        let far = Area {
            x: i32::MAX,
            y: i32::MIN,
            width: i32::MAX,
            height: i32::MAX,
        };
        assert!(!reachable(far, &[MAIN]));
        assert!(rescue(far, &[MAIN]).is_some());
        assert_eq!(Area::new(0, 0, u32::MAX, 1).width, i32::MAX);
    }
}
