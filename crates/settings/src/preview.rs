//! The settings application's previews, registered in Rust because the page they open is assembled by [`crate::panel`] from a nav and a search rather than owned by one `.rsx` component. The forms on it are `.rsx`; the window around them is not.

use telar::preview::{Preview, PreviewSurface, preview};
use telar::{LayoutError, LayoutItem};

/// The float this application opens in (`ModuleOverride::float_size`), so both previews are laid out at the size the user actually reads them at.
const FLOAT: PreviewSurface = PreviewSurface::new(920.0, 680.0);

pub fn previews() -> Vec<Preview> {
    vec![
        preview!(settings, "Settings panel", |_| {
            crate::panel::settings_panel(FLOAT.height)
        })
        .surface(FLOAT),
        preview!(settings, "A page of switches", |_| switches_page()).surface(FLOAT),
        preview!(settings, "The application list", |_| applications_page()).surface(FLOAT),
    ]
}

/// The panel opened on the applications page — the shell's one virtualized list, and the only place a preview can show that a window onto thousands of rows still draws the dozen that are on screen.
fn applications_page() -> Result<Box<dyn LayoutItem>, LayoutError> {
    services::apps::seed(
        (1..=200)
            .map(|n| services::apps::App {
                id: format!("org.example.app{n:03}"),
                name: format!("Application {n:03}"),
                exec: format!("app{n:03}"),
                ..services::apps::App::default()
            })
            .collect(),
    );
    page("applications")
}

/// The panel opened on a page of toggles. The application's first page is text fields and color swatches, so previewing only that leaves every switch in the settings unseen — and they are the rows the catalog's `toggle` draws.
fn switches_page() -> Result<Box<dyn LayoutItem>, LayoutError> {
    page("notifications")
}

/// The panel opened on the page `label` names.
fn page(label: &str) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let at = crate::pages::PAGES
        .iter()
        .position(|page| page.label == label)
        .unwrap_or(0);
    util::state::kept("settings.page", || telar::signal(0usize)).set(at);
    crate::panel::settings_panel(FLOAT.height)
}
