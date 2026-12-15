//! PC Settings hub (backlog row 423; owner-endorsed PC Settings guidance of
//! 2026-12-15, OWNER_QUEUE Q54): one entry in Options that lists the
//! settings by category ([research](../../../docs/OPTIONS_MENUS.md)).
//!
//! - AUTHORED: the original has no such hub. Its Options are six buttons
//!   (Profile, Driving, OSD, Graphics, Sound, Bonus) on the title screen and
//!   a shorter list in the pause menu (docs/OPTIONS_MENUS.md section 1). The
//!   hub is reached from both, as one more row of the Options list.
//! - Seven categories in the guidance's order. A category whose page is
//!   not built yet is greyed, as the original greys an item with nothing to
//!   choose (`disable_on_one_option`), and its help line says where its
//!   settings are now.
//! - Display works: the window, render height, present mode, refresh-rate
//!   hint and frame latency rows of the Video screen, with the same values,
//!   help lines and saving (`[video]` keys of settings.ini). A row that does
//!   nothing on this platform is greyed: the window rows on phones, the
//!   refresh-rate hint on the desktop.
//! - The page look (row 424) stays the pause menu's panel until the
//!   original page layout is agreed with Codex.
use crate::front_end::VideoRow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Display,
    Graphics,
    Performance,
    Audio,
    Controls,
    Keys,
    System,
}

/// (category, label, help line). The labels are the port's own (no
/// language string exists for them; translations are row 432).
pub const CATEGORIES: [(Category, &str, &str); 7] = [
    (
        Category::Display,
        "Display",
        "Window, full screen, render height, vsync, refresh rate and frame latency.",
    ),
    (
        Category::Graphics,
        "Graphics",
        "Not here yet: anti-aliasing, Picture, field of view, detail and Advanced Settings are in Options > Video.",
    ),
    (
        Category::Performance,
        "Performance",
        "Not here yet: the FPS counter, frame rate limit and refresh pacing are in Options > Video.",
    ),
    (
        Category::Audio,
        "Audio",
        "Not here yet: volumes, speakers and headphones are in Options > Sound.",
    ),
    (
        Category::Controls,
        "Controls",
        "Not here yet: steering and pedal response are in Options > Advanced with a wheel; driver aids are in Race Options.",
    ),
    (
        Category::Keys,
        "Buttons and keys",
        "Not here yet: keys and buttons are changed in settings.ini.",
    ),
    (Category::System, "System", "Not here yet."),
];

/// A category with a working page.
pub fn built(category: Category) -> bool {
    category == Category::Display
}

/// The Display page's rows, in the Video screen's order.
pub const DISPLAY_ROWS: [VideoRow; 6] = [
    VideoRow::DisplayMode,
    VideoRow::WindowSize,
    VideoRow::RenderHeight,
    VideoRow::PresentMode,
    VideoRow::Refresh,
    VideoRow::Latency,
];

/// Whether a Display row does anything on this platform: the window rows
/// only on the desktop, the refresh-rate hint only on Android.
pub fn applies(row: VideoRow) -> bool {
    let phone = cfg!(target_os = "android");
    match row {
        VideoRow::DisplayMode | VideoRow::WindowSize => !phone,
        VideoRow::Refresh => phone,
        _ => true,
    }
}

/// The hub row of a category.
pub fn index(category: Category) -> usize {
    CATEGORIES.iter().position(|c| c.0 == category).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seven_categories_in_the_guidance_order_and_only_display_is_built() {
        let labels: Vec<_> = CATEGORIES.iter().map(|c| c.1).collect();
        assert_eq!(
            labels,
            [
                "Display",
                "Graphics",
                "Performance",
                "Audio",
                "Controls",
                "Buttons and keys",
                "System"
            ]
        );
        assert_eq!(CATEGORIES.iter().filter(|c| built(c.0)).count(), 1);
        assert_eq!(index(Category::Display), 0);
        assert_eq!(index(Category::System), 6);
    }

    #[test]
    fn display_rows_grey_by_platform() {
        let phone = cfg!(target_os = "android");
        assert_eq!(applies(VideoRow::DisplayMode), !phone);
        assert_eq!(applies(VideoRow::WindowSize), !phone);
        assert_eq!(applies(VideoRow::Refresh), phone);
        assert!(applies(VideoRow::RenderHeight));
        assert!(applies(VideoRow::PresentMode));
        assert!(applies(VideoRow::Latency));
    }
}
