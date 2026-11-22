//! The launcher and the application list behind it.
//!
//! What is left here is the forms this area cannot say in `.rsx`: the ones whose rows are a list the machine decides the length of. The static-shape forms are `.rsx` components beside this file.

use telar::{
    Accessible, AlignItems, Container, Input, LayoutError, LayoutItem, LayoutStyle, Reactive,
    ReactiveList, RwSignal, SizeDimension, StyledContainer, Text, VirtualList, box_item, signal,
};
use ui::scale::{paint, space};

use crate::form::*;
use crate::table::*;
use config::LauncherConfig;
use config::theme::{FontRole, NordTheme};
use services::apps::{self, App};
use ui::form::text_row::{TextRowProps, text_row};
use ui::icon::icon_view;

/// How many rows either side of the window are built ahead, so a fast scroll does not show a blank strip while the next batch is constructed.
const OVERSCAN: usize = 6;

/// The space between two rows, carried as each row's own bottom margin rather than as a gap on the list: a container gap makes the real pitch `height + gap`, which is not the number the window is divided by.
const ROW_GAP: f32 = 6.0;

/// One row's exact pitch, which a virtualized list divides by to decide what is on screen — so the row is *given* this height rather than assumed to have it. Its parts are the icon field (a `Body` line at 1.6 leading, plus its own 4px above and below), the row's 6px above and below, and the gap under it.
fn row_pitch(theme: NordTheme) -> f32 {
    theme.font(FontRole::Body) * 1.6 + 8.0 + 12.0 + ROW_GAP
}

/// The installed applications, as the launcher sees them.
///
/// `[launcher] favorites` and `hidden` are lists of desktop-entry ids, and a user does not know their software by desktop-entry id — the CSV fields these replace asked them to type `org.gnome.Nautilus` from memory. Here the list is the control: every application it found, each with the two switches and the icon override that are the only per-app settings there are.
pub(crate) fn apps_section() -> Result<Box<dyn LayoutItem>, LayoutError> {
    let (config, path) = crate::form::source();
    let theme = telar::use_theme::<NordTheme>();
    let query = signal(String::new());
    let favorites = signal(config.launcher.favorites.clone());
    let hidden = signal(config.launcher.hidden.clone());
    let icons = signal(config.launcher.icons.clone());

    let installed = signal(apps::all());
    let sink = installed;
    platform_wayland::watch(apps::subscribe, move |apps| sink.set(apps));

    let search = text_row(
        TextRowProps::props()
            .label(Reactive::of(|| telar::t!("settings.field.search")))
            .value(query)
            .placeholder("firefox")
            .build(),
    )?;

    let source_apps = installed.read_only();
    let source_query = query.read_only();
    let source_favorites = favorites.read_only();
    let source_hidden = hidden.read_only();
    let rows = move || {
        // Every signal read out before any of them is mapped: `matching` does no reactive work, but a `with` over one while reading the next is the borrow panic this file keeps documenting.
        let apps = source_apps.get();
        let query = source_query.get();
        let favorites = source_favorites.get();
        let hidden = source_hidden.get();
        matching(&apps, &query)
            .into_iter()
            .map(|app| AppRow {
                favorite: favorites.contains(&app.id),
                hidden: hidden.contains(&app.id),
                app,
            })
            .collect()
    };
    let key = |row: &AppRow| format!("{}|{}|{}", row.app.id, row.favorite, row.hidden);
    let build = {
        let (favorites, hidden, icons) = (favorites, hidden, icons);
        move |row: AppRow| app_row(row, favorites, hidden, icons, theme)
    };

    // Every application the machine has, not a capped slice of them: a list this long only ever shows a dozen rows, so it builds the dozen. Outside a page — a preview, a test — there is no scroll window to compute one against, and a plain list is both correct and what the caller can see anyway.
    let list = match crate::form::viewport() {
        Some(viewport) => VirtualList::new(
            LayoutStyle::new().flex_column(),
            viewport,
            row_pitch(theme),
            OVERSCAN,
            rows,
            key,
            move |_index, row| build(row),
        )?,
        None => ReactiveList::new(rows, key, build, 0.0)?,
    };

    let count_apps = installed.read_only();
    let count_query = query.read_only();
    let count = Text::declaring(
        move || {
            let apps = count_apps.get();
            let query = count_query.get();
            let shown = matching(&apps, &query).len();
            telar::t!(
                "settings.apps.count",
                shown = shown.to_string(),
                total = apps.len().to_string()
            )
        },
        LayoutStyle::new(),
        move |inherited| theme.text_over(inherited, FontRole::Caption, theme.muted),
    )?;

    let path = path.to_path_buf();
    let save = save_button(
        SaveButtonProps::props()
            .label(telar::Reactive::of(|| telar::t!("settings.save.apps")))
            .on_press(std::rc::Rc::new(move || {
                persist_with(&path, "launcher", |current| LauncherConfig {
                    favorites: favorites.peek(),
                    hidden: hidden.peek(),
                    icons: icons.peek(),
                    ..current.launcher.clone()
                });
            }))
            .build(),
    )?;

    section(
        || telar::t!("settings.section.apps"),
        vec![search, box_item(count), Box::new(list)],
        save,
        theme,
    )
}

/// One application in the database list, and the two switches it carries.
#[derive(Clone, Debug, PartialEq)]
struct AppRow {
    app: App,
    favorite: bool,
    hidden: bool,
}

/// The applications a query narrows to. Sorted by name rather than left in scan order, because the directories are read most-specific-first and a user browsing a list expects an alphabet.
fn matching(apps: &[App], query: &str) -> Vec<App> {
    let needle = query.trim().to_lowercase();
    let mut found: Vec<App> = apps
        .iter()
        .filter(|app| {
            needle.is_empty()
                || app.haystack().to_lowercase().contains(&needle)
                || app.id.to_lowercase().contains(&needle)
        })
        .cloned()
        .collect();
    found.sort_by_key(|app| app.name.to_lowercase());
    found
}

fn app_row(
    row: AppRow,
    favorites: RwSignal<Vec<String>>,
    hidden: RwSignal<Vec<String>>,
    icons: RwSignal<std::collections::HashMap<String, String>>,
    theme: NordTheme,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let id = row.app.id.clone();
    let declared = row.app.icon.clone();
    let override_now = icons.peek().get(&id).cloned().unwrap_or_default();
    let reference = if override_now.trim().is_empty() {
        declared.clone()
    } else {
        override_now.clone()
    };

    let icon = ui::icon::app_icon_view(&reference, 24.0)?.unwrap_or(icon_view(
        || "app-window".to_string(),
        move || theme.muted,
        24.0,
    )?);

    let name = row.app.name.clone();
    let shown_name = name.clone();
    let name_text = Text::declaring(
        move || shown_name.clone(),
        LayoutStyle::new(),
        move |inherited| theme.text_over(inherited, FontRole::Body, theme.text),
    )?;
    let subtitle = id.clone();
    let id_text = Text::declaring(
        move || subtitle.clone(),
        LayoutStyle::new(),
        move |inherited| theme.text_over(inherited, FontRole::Caption, theme.subtle),
    )?;
    let labels = Container::new(
        LayoutStyle::new()
            .flex_column()
            .flex_grow(1.0)
            .min_width(0.0)
            .gap(space::xs()),
        vec![box_item(name_text), box_item(id_text)],
    )?;

    // An `RwSignal<String>` per row rather than one field the Save button reads back: a save that walked two hundred rows would have to hold two hundred signals it almost never uses. The field feeds the shared map through an effect instead, and `keeping` ties that effect to this row's lifetime — a bare `effect(…)` statement runs once and stops, which is the trap `shared::reactive` exists to document.
    let icon_field = signal(override_now);
    let watched = icon_field.read_only();
    let key = id.clone();
    telar::effect(move || {
        let text = watched.get();
        let mut map = icons.peek();
        let changed = match text.trim() {
            "" => map.remove(&key).is_some(),
            icon => map.insert(key.clone(), icon.to_string()).as_deref() != Some(icon),
        };
        if changed {
            icons.set(map);
        }
    });
    let placeholder = if declared.trim().is_empty() {
        telar::t!("settings.apps.no_icon")
    } else {
        declared.clone()
    };
    let boxed_icon_field = StyledContainer::new(
        LayoutStyle::new()
            .width(150.0)
            .flex_shrink(0.0)
            .padding_horizontal(space::md())
            .padding_vertical(space::sm()),
        paint::field(theme.base),
        vec![box_item(
            Input::declaring(
                icon_field,
                LayoutStyle::new()
                    .flex_grow(1.0)
                    .height(theme.font(FontRole::Body) * 1.6),
                move |inherited| theme.text_over(inherited, FontRole::Caption, theme.text),
            )?
            .placeholder(placeholder)
            .a11y_label({
                let name = name.clone();
                move || telar::t!("settings.apps.icon", name = name.clone())
            }),
        )],
    )?;

    let star = toggle_pill(
        "star",
        {
            let name = name.clone();
            move || telar::t!("settings.apps.favorite", name = name.clone())
        },
        row.favorite,
        theme.yellow,
        theme,
        toggle_membership(favorites, id.clone()),
    )?;
    let eye = toggle_pill(
        "eye-off",
        move || telar::t!("settings.apps.hide", name = name.clone()),
        row.hidden,
        theme.red,
        theme,
        toggle_membership(hidden, id),
    )?;

    let row = StyledContainer::new(
        LayoutStyle::new()
            .flex_row()
            .align_items(AlignItems::CENTER)
            .gap(space::lg())
            .padding_horizontal(space::lg())
            .padding_vertical(space::md())
            .height(row_pitch(theme) - ROW_GAP)
            .margin_block_end(ROW_GAP)
            .width(SizeDimension::Percent(1.0)),
        paint::md(theme.base),
        vec![
            icon,
            Box::new(labels),
            Box::new(boxed_icon_field),
            star,
            eye,
        ],
    )?;
    // The wrapper is what holds the field's effect for exactly this row's lifetime; it paints nothing and is full-width, which is what the row already is.
    Ok(Box::new(row))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_application_list_narrows_alphabetically_and_keeps_every_match() {
        let app = |id: &str, name: &str, keyword: &str| apps::App {
            id: id.to_string(),
            name: name.to_string(),
            keywords: vec![keyword.to_string()],
            ..apps::App::default()
        };
        let installed = vec![
            app("zed", "Zed", "editor"),
            app("firefox", "Firefox", "www"),
            app("org.gnome.Nautilus", "Files", "browser"),
        ];

        let names = |query: &str| {
            matching(&installed, query)
                .into_iter()
                .map(|a| a.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(""),
            vec!["Files", "Firefox", "Zed"],
            "an alphabet, not the order the directories were scanned in"
        );
        assert_eq!(names("www"), vec!["Firefox"], "keywords are searchable");
        assert_eq!(
            names("nautilus"),
            vec!["Files"],
            "so is the desktop id, which is what the config actually stores"
        );
        assert!(names("zzz-no-such-app").is_empty());

        // No bound: the list is virtualized, so a machine with thousands of entries costs the dozen rows that are on screen rather than one widget per application. A cap here used to be the only defense, and it made the entries past it unreachable by anything but a search.
        let many: Vec<apps::App> = (0..2_000)
            .map(|i| app(&format!("app{i}"), &format!("App {i:04}"), ""))
            .collect();
        assert_eq!(matching(&many, "").len(), 2_000);
    }
}
