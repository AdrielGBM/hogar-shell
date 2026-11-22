use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use telar::{
    Accessible, AlignItems, AssetError, AssetState, Color, Container, IntoReading, JustifyContent,
    LayoutError, LayoutItem, LayoutStyle, ObjectFit, ReactiveList, ReadSignal, RectStyle,
    StyledContainer, Svg, SvgData, Tone, use_theme,
};
use telar_components::{SpinnerProps, spinner};
use util::asset::{Load, Loader, Retry};

use crate::chrome::Chrome;
use config::IconMask;
use config::theme::NordTheme;

mod freedesktop;
mod mask;
mod picker;
pub use freedesktop::{AppIcon, IconTheme, installed_icon_themes, resolve_app_icon};
pub(crate) use picker::grid_preview;
pub use picker::icon_picker_overlay;

/// An **application's own** icon at `size`, cut to `[icons] mask`, or `None` when `reference` resolves to nothing. A reader skips it as decoration until whoever places it names it with `a11y_label`.
///
/// Distinct from [`icon_view`], which fetches a themable Iconify glyph and tints it: this renders the app's artwork untinted and at its own colors, which is what a notification card, a window chip and a launcher row all want. Resolution follows the freedesktop icon spec via [`resolve_app_icon`] and is memoized per surface.
pub fn app_icon_view(
    reference: &str,
    size: f32,
) -> Result<Option<Box<dyn LayoutItem>>, LayoutError> {
    app_icon_view_tinted(reference, size, None)
}

/// [`app_icon_view`] with an optional flat tint (the tray's `recolor`): only vector artwork takes one, since decoded pixels have no "shape" to repaint, and a tinted icon is a silhouette of its own that is never cut to the mask.
pub fn app_icon_view_tinted(
    reference: &str,
    size: f32,
    tint: Option<Color>,
) -> Result<Option<Box<dyn LayoutItem>>, LayoutError> {
    let mask = match tint.is_some() || is_symbolic(reference) {
        true => IconMask::None,
        false => configured_mask(),
    };
    app_icon_masked(reference, size, tint, mask)
}

/// An icon a theme names beside a menu entry's label, at `size` and never cut to the mask: it marks the entry, not the application.
pub fn menu_icon_view(
    reference: &str,
    size: f32,
) -> Result<Option<Box<dyn LayoutItem>>, LayoutError> {
    app_icon_masked(reference, size, None, IconMask::None)
}

/// `icon`, `size` across, cut to `[icons] mask` — for an application's artwork that did not come from an icon theme, such as a tray item's own pixels.
pub fn masked_app_icon(
    icon: Box<dyn LayoutItem>,
    size: f32,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    mask::masked(icon, size, configured_mask()).map(Accessible::a11y_decorative)
}

fn app_icon_masked(
    reference: &str,
    size: f32,
    tint: Option<Color>,
    mask: IconMask,
) -> Result<Option<Box<dyn LayoutItem>>, LayoutError> {
    let Some(icon) = resolve_app_icon(reference) else {
        return Ok(None);
    };
    let style = LayoutStyle::new().width(size).height(size).flex_shrink(0.0);
    let widget: Box<dyn LayoutItem> = match icon {
        AppIcon::Vector(svg) => Box::new(Svg::new(
            style,
            move || svg.clone(),
            move || tint,
            || ObjectFit::Contain,
        )?),
        AppIcon::Raster(data) => Box::new(telar::Image::new(
            style,
            move || data.clone(),
            || telar::Raster::Smooth,
            || ObjectFit::Contain,
        )?),
    };
    mask::masked(widget, size, mask).map(|icon| Some(icon.a11y_decorative()))
}

/// Whether `reference` names a symbolic icon: a one-color glyph drawn to be tinted, which a mask would only clip.
fn is_symbolic(reference: &str) -> bool {
    let stem = [".svg", ".png"]
        .iter()
        .find_map(|extension| reference.strip_suffix(extension))
        .unwrap_or(reference);
    stem.ends_with("-symbolic")
}

/// `[icons] mask` as the chrome in scope says it, else as the running config does.
fn configured_mask() -> IconMask {
    Chrome::current()
        .map(|chrome| chrome.config.icons.mask)
        .or_else(|| config::config().map(|config| config.icons.mask))
        .unwrap_or_default()
}

/// A transient download failure (the shell often starts before the network is up at login) keeps the icon on its spinner and re-tries a bounded number of times, so icons self-heal once connectivity arrives without hammering the endpoint over a genuine 404.
const MAX_ATTEMPTS: u32 = 8;
const RETRY_DELAY: Duration = Duration::from_secs(4);

/// A network icon addressed as `set/name` (Iconify layout). A bare name takes the configured default set; `set:name` overrides it inline, so many sets flow through one endpoint.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct IconId {
    set: String,
    name: String,
}

impl IconId {
    fn parse(raw: &str, default_set: &str) -> Self {
        match raw.split_once(':') {
            Some((set, name)) if !set.is_empty() && !name.is_empty() => Self {
                set: set.to_string(),
                name: name.to_string(),
            },
            _ => Self {
                set: default_set.to_string(),
                name: raw.to_string(),
            },
        }
    }

    fn cache_path(&self, root: &Path) -> PathBuf {
        root.join(&self.set).join(format!("{}.svg", self.name))
    }

    fn url(&self, provider: &str) -> String {
        format!(
            "{}/{}/{}.svg",
            provider.trim_end_matches('/'),
            self.set,
            self.name
        )
    }
}

/// Where the download worker fetches from and caches to; owned on its own thread, so it holds only `Send` data.
#[derive(Clone)]
struct FetchConfig {
    provider: String,
    cache_dir: PathBuf,
}

/// The process-wide icon registry: a glyph or a set's names is a signal that starts `Loading` and advances as its download lands. All surfaces share the UI thread, so one store serves them all, rebuilt when the provider or the default set it was built from changes.
struct IconStore {
    glyphs: Loader<IconId, Arc<SvgData>>,
    collections: Loader<String, Vec<String>>,
    cache_dir: PathBuf,
    default_set: String,
    provider: String,
}

impl IconStore {
    fn new(icons: &config::IconsConfig) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .build()
            .into();
        let fetch = FetchConfig {
            provider: icons.provider.clone(),
            cache_dir: cache_dir(),
        };
        let glyph_agent = agent.clone();
        let glyphs = Loader::retrying(
            Retry {
                attempts: MAX_ATTEMPTS,
                delay: RETRY_DELAY,
                gave_up: |id: &IconId| {
                    tracing::warn!(
                        "icon '{}:{}' gave up after {MAX_ATTEMPTS} attempts; check the name and the [icons] provider",
                        id.set,
                        id.name
                    )
                },
            },
            move |id: &IconId| load_icon(id, &fetch, &glyph_agent),
        );
        let provider = icons.provider.clone();
        let collections = Loader::new(move |set: &String| load_collection(&provider, set, &agent));
        Self {
            glyphs,
            collections,
            cache_dir: cache_dir(),
            default_set: icons.default_set.clone(),
            provider: icons.provider.clone(),
        }
    }

    /// `name`, read off the disk cache on the frame it is asked for when a previous download left it there — which is also what lets a `[preview]`, where no worker runs, draw real icons.
    fn svg(&self, name: &str) -> ReadSignal<Load<Arc<SvgData>>> {
        self.glyphs
            .get(IconId::parse(name, &self.default_set), |id| {
                cached_icon(id, &self.cache_dir)
            })
    }

    fn retire(self) {
        self.glyphs.retire();
        self.collections.retire();
    }
}

thread_local! {
    static STORE: RefCell<Option<IconStore>> = const { RefCell::new(None) };
}

fn with_store<R>(read: impl FnOnce(&IconStore) -> R) -> R {
    ensure_store();
    STORE.with(|s| {
        read(
            s.borrow()
                .as_ref()
                .expect("ensure_store initializes the icon store"),
        )
    })
}

/// A reactive icon widget: shows the self-animating [`spinner`] while the glyph downloads, then swaps to the tinted SVG once it lands. `name`, `tint` and `size` are reactive, so the icon re-resolves when any changes (e.g. battery ↔ charging, or a host laid out at another size). A reader skips it, spinner included, as decoration until whoever places it names it with `a11y_label`.
pub fn icon_view(
    name: impl Fn() -> String + 'static,
    tint: impl Fn() -> Color + Clone + 'static,
    size: impl IntoReading<f32>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let icon_stroke = use_theme::<NordTheme>().icon_stroke;
    let size = size.into_reading();
    let source = move || vec![(icon_state(&name()), size.get())];
    let key = |(state, size): &(AssetState<Arc<SvgData>>, f32)| {
        (state.as_ready().map(|svg| svg.id()), size.to_bits())
    };
    let build = move |(state, size): (AssetState<Arc<SvgData>>, f32)| -> Result<Box<dyn LayoutItem>, LayoutError> {
        match state {
            AssetState::Ready(svg) => {
                let tint = tint.clone();
                let widget = Svg::new(
                    LayoutStyle::new().width(size).height(size),
                    move || svg.clone(),
                    move || Some(tint()),
                    || ObjectFit::Contain,
                )?
                .with_stroke(move || icon_stroke);
                Ok(Box::new(widget))
            }
            // A glyph that has run out of retries is not still loading, and must not keep spinning as though it were: an unreachable provider and a misspelled icon name would look identical to a working one forever. It settles into a dim placeholder instead, which reads as "this icon is missing".
            AssetState::Failed(_) => {
                let tint = tint.clone();
                // Inset so the placeholder reads as a gap in the row rather than a filled chip, and keeps the module's footprint identical to a loaded glyph so nothing shifts when it settles.
                let inset = (size * 0.25).max(1.0);
                let side = size - inset * 2.0;
                Ok(Box::new(StyledContainer::new(
                    LayoutStyle::new()
                        .width(side)
                        .height(side)
                        .margin(telar::Margin::all(inset)),
                    move |_| RectStyle::filled(tint().with_alpha(0.3), side * 0.25),
                    vec![],
                )?))
            }
            AssetState::Loading => {
                let tint = tint.clone();
                let spinner = spinner(
                    SpinnerProps::props()
                        .tone(telar::Reactive::of(move || Tone::Color(tint())))
                        .build(),
                )?;
                Ok(Box::new(Container::new(
                    LayoutStyle::new()
                        .flex_row()
                        .width(size)
                        .height(size)
                        .align_items(AlignItems::CENTER)
                        .justify_content(JustifyContent::CENTER),
                    vec![spinner],
                )?))
            }
        }
    };
    Ok(Box::new(
        ReactiveList::new(source, key, build, 0.0)?.a11y_decorative(),
    ))
}

/// Whether `name` has been requested from the icon store yet — i.e. some widget read it via [`icon_view`]. Test-only, so a picker test can assert a cell actually became visible and asked for its glyph.
#[cfg(test)]
pub(crate) fn was_requested(name: &str) -> bool {
    STORE.with(|s| {
        s.borrow()
            .as_ref()
            .is_some_and(|store| store.glyphs.has(&IconId::parse(name, &store.default_set)))
    })
}

/// The current load state of `name`, subscribing the caller so it re-renders as the icon resolves. `name` is a bare glyph (`bell`) or a `set:name` for another Iconify set (`mdi:home`).
pub(crate) fn icon_state(name: &str) -> AssetState<Arc<SvgData>> {
    match with_store(|store| store.svg(name)).get() {
        Load::Loading => AssetState::Loading,
        Load::Ready(svg) => AssetState::Ready(svg),
        Load::Missing => {
            AssetState::Failed(AssetError::permanent(format!("no icon is called `{name}`")))
        }
    }
}

/// The `[icons]` config to resolve against: the chrome in scope, else the config the shell is running.
///
/// Falling back to `IconsConfig::default()` here would be wrong, not merely imprecise. Something built outside any area has no chrome in scope, so with a customized `[icons]` it would disagree with the bar about the store's config and [`ensure_store`] would tear the store down and rebuild it on every panel open — canceling every in-flight download in the process.
fn icons_config() -> config::IconsConfig {
    Chrome::current()
        .map(|chrome| chrome.config.icons.clone())
        .or_else(|| config::config().map(|c| c.icons.clone()))
        .unwrap_or_default()
}

/// Builds the process-wide icon store. Idempotent: a call with the same provider and default set is a no-op, whatever the rest of `[icons]` says, so the reload path can call it unconditionally, and a changed one replaces the store — freeing every signal the old one handed out and stopping its workers — which is how editing the provider or default set takes effect.
pub fn init_store(icons: &config::IconsConfig) {
    let unchanged = STORE.with(|s| {
        s.borrow().as_ref().is_some_and(|store| {
            store.provider == icons.provider && store.default_set == icons.default_set
        })
    });
    if unchanged {
        return;
    }
    let replaced = STORE.with(|s| s.borrow_mut().replace(IconStore::new(icons)));
    if let Some(old) = replaced {
        old.retire();
    }
}

/// Lazy fallback for call sites the shell's startup doesn't reach — a headless render, a unit test. The running shell builds the store up front via [`init_store`]; this only fills in when nothing has.
fn ensure_store() {
    if STORE.with(|s| s.borrow().is_none()) {
        init_store(&icons_config());
    }
}

/// The glyph as a previous download left it on disk, or `None` when it was never fetched.
fn cached_icon(id: &IconId, cache_dir: &Path) -> Option<Arc<SvgData>> {
    let text = fs::read_to_string(id.cache_path(cache_dir)).ok()?;
    SvgData::from_str(&text).ok().map(Arc::new)
}

/// The glyph from the disk cache, else downloaded and cached. A cache write that fails goes unreported: the glyph is already parsed and in hand, and all it costs is a download next time.
///
/// Written with [`util::fs::write_atomic`] directly rather than through the writer's queue: the name is the icon's id, so there is no order between writes to protect, only a file that [`cached_icon`] must never read half-written.
fn load_icon(id: &IconId, fetch: &FetchConfig, agent: &ureq::Agent) -> Option<Arc<SvgData>> {
    if let Some(svg) = cached_icon(id, &fetch.cache_dir) {
        return Some(svg);
    }
    let path = id.cache_path(&fetch.cache_dir);

    let body = agent
        .get(&id.url(&fetch.provider))
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    if !body.contains("<svg") {
        return None;
    }
    let svg = SvgData::from_str(&body).ok()?;
    let _ = util::fs::write_atomic(&path, body.as_bytes());
    Some(Arc::new(svg))
}

fn cache_dir() -> PathBuf {
    util::paths::cache_dir().join("icons")
}

#[derive(Deserialize)]
struct CollectionResponse {
    #[serde(default)]
    uncategorized: Vec<String>,
    #[serde(default)]
    categories: HashMap<String, Vec<String>>,
}

/// Icon set `set`'s names from the configured provider's `/collection` endpoint, as `set:name` ids ready for [`icon_view`] — or `Missing` for a provider that cannot list icons. Fetched once per set for as long as the `[icons]` config holds, so reopening the picker reuses the list, and owned by the store rather than by the picker that first asked.
pub fn icon_collection(set: &str) -> ReadSignal<Load<Vec<String>>> {
    with_store(|store| store.collections.get(set.to_string(), |_| None))
}

fn load_collection(provider: &str, set: &str, agent: &ureq::Agent) -> Option<Vec<String>> {
    let url = format!(
        "{}/collection?prefix={}",
        provider.trim_end_matches('/'),
        set
    );
    let body = agent
        .get(&url)
        .call()
        .ok()?
        .body_mut()
        .read_to_string()
        .ok()?;
    let collection = serde_json::from_str::<CollectionResponse>(&body).ok()?;
    let ids = collection_ids(set, collection);
    (!ids.is_empty()).then_some(ids)
}

/// Flattens a `/collection` response (uncategorized plus every category) into a sorted, de-duplicated list of `set:name` ids.
fn collection_ids(set: &str, collection: CollectionResponse) -> Vec<String> {
    let mut names = collection.uncategorized;
    for list in collection.categories.into_values() {
        names.extend(list);
    }
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| format!("{set}:{name}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_parsing_splits_set_and_defaults() {
        let bare = IconId::parse("bell", "lucide");
        assert_eq!((bare.set.as_str(), bare.name.as_str()), ("lucide", "bell"));
        let qualified = IconId::parse("mdi:home", "lucide");
        assert_eq!(
            (qualified.set.as_str(), qualified.name.as_str()),
            ("mdi", "home")
        );
        let empty_set = IconId::parse(":oops", "lucide");
        assert_eq!(
            empty_set.set, "lucide",
            "a leading colon is not a set override"
        );
    }

    #[test]
    fn url_and_cache_path_follow_iconify_layout() {
        let id = IconId::parse("mdi:home", "lucide");
        assert_eq!(
            id.url("https://api.iconify.design/"),
            "https://api.iconify.design/mdi/home.svg",
            "trailing slash on the provider does not double up"
        );
        let root = PathBuf::from("/cache");
        assert_eq!(id.cache_path(&root), PathBuf::from("/cache/mdi/home.svg"));
    }

    #[test]
    fn icon_state_is_loading_without_a_surface_a_network_or_a_cached_copy() {
        assert!(
            matches!(
                icon_state("hogar-shell-test:nothing-was-ever-cached-here"),
                AssetState::Loading
            ),
            "with no event loop and nothing on disk the icon has nothing to resolve from, so it stays on its spinner"
        );
    }

    /// The other half of that: a glyph a previous run already downloaded is readable without the worker, which is what makes a `[preview]` — where `watch` starts none — draw real icons instead of a page of spinners.
    #[test]
    fn a_cached_glyph_resolves_with_no_worker_to_ask() {
        let root = std::env::temp_dir().join(format!("hogar-shell-icon-{}", std::process::id()));
        let id = IconId::parse("mdi:home", "lucide");
        let path = id.cache_path(&root);
        fs::create_dir_all(path.parent().expect("the cache path has a set directory")).unwrap();
        fs::write(
            &path,
            r#"<svg viewBox="0 0 16 16"><path d="M0 0h16v16H0z"/></svg>"#,
        )
        .unwrap();

        assert!(cached_icon(&id, &root).is_some(), "read back off disk");
        assert!(
            cached_icon(&IconId::parse("mdi:absent", "lucide"), &root).is_none(),
            "and a glyph nobody downloaded is still a miss"
        );
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn init_store_is_idempotent_and_rebuilds_only_on_a_config_change() {
        use config::IconsConfig;

        let base = IconsConfig::default();
        init_store(&base);
        // Requesting an icon registers its signal. Whether that registration survives is what distinguishes a no-op from a rebuild — a rebuild drops the store, and with it every in-flight download.
        let _ = icon_state("bell");
        assert!(was_requested("bell"), "the icon was registered");

        init_store(&base);
        assert!(
            was_requested("bell"),
            "an unchanged config must not tear the store down — doing so cancels every in-flight download"
        );
        init_store(&IconsConfig {
            app_icon_theme: "Papirus".to_string(),
            mask: config::IconMask::Squircle,
            ..base.clone()
        });
        assert!(
            was_requested("bell"),
            "nor must a change the store does not read, such as the app icon theme or the mask"
        );

        let changed = IconsConfig {
            default_set: "mdi".to_string(),
            ..IconsConfig::default()
        };
        init_store(&changed);
        let rebuilt = STORE.with(|s| s.borrow().as_ref().map(|store| store.default_set.clone()));
        assert_eq!(
            rebuilt.as_deref(),
            Some("mdi"),
            "a changed [icons] config re-resolves icons against the new set"
        );
        assert!(
            !was_requested("bell"),
            "and the old set's cached signals go with it"
        );

        // Leave the thread-local as the rest of the suite expects to find it.
        STORE.with(|s| *s.borrow_mut() = None);
    }

    /// A changed `[icons]` config frees every signal the old store handed out — one per glyph, one per loaded set — rather than leaving them in the runtime's arena for as long as the shell runs.
    #[test]
    fn replacing_the_store_frees_every_signal_it_held() {
        use config::IconsConfig;

        STORE.with(|s| *s.borrow_mut() = None);

        let base = IconsConfig::default();
        init_store(&base);
        let icon_handle = STORE.with(|s| s.borrow().as_ref().unwrap().svg("bell"));
        let collection_handle = icon_collection("lucide");
        assert!(icon_handle.is_alive(), "the store just made it");
        assert!(collection_handle.is_alive(), "the collection just made it");

        let changed = IconsConfig {
            default_set: "mdi".to_string(),
            ..IconsConfig::default()
        };
        init_store(&changed);

        assert!(
            !icon_handle.is_alive(),
            "a replaced store must free the signals it handed out"
        );
        assert!(
            !collection_handle.is_alive(),
            "and the collection cache's signals along with it"
        );

        STORE.with(|s| *s.borrow_mut() = None);
    }

    #[test]
    fn a_collection_outlives_the_picker_that_first_asked_for_it() {
        STORE.with(|s| *s.borrow_mut() = None);
        let picker = telar::owner_scope();
        let owner = picker.id();
        let first = icon_collection("lucide");
        drop(picker);
        telar::dispose_owner(owner);

        let again = icon_collection("lucide");
        assert_eq!(
            again.get(),
            Load::Loading,
            "the next picker reads the same live entry rather than a handle its predecessor's teardown freed"
        );
        assert_eq!(
            first.peek(),
            again.peek(),
            "one entry per set, not a download per picker"
        );
        STORE.with(|s| *s.borrow_mut() = None);
    }

    #[test]
    fn collection_ids_flattens_prefixes_sorts_and_dedups() {
        let response: CollectionResponse = serde_json::from_str(
            r#"{"prefix":"lucide","uncategorized":["home","bell"],"categories":{"Arrows":["arrow-up","home"]}}"#,
        )
        .unwrap();
        let ids = collection_ids("lucide", response);
        // Uncategorized + every category, prefixed with the set, sorted, with the duplicate `home` removed.
        assert_eq!(
            ids,
            vec![
                "lucide:arrow-up".to_string(),
                "lucide:bell".to_string(),
                "lucide:home".to_string(),
            ]
        );
    }
    /// What an application's icon is drawn through, for each mask: nothing for `none`, a rounded box half its size round for `circle`, a path for `squircle` — and the artwork itself inside every one.
    #[test]
    fn an_app_icon_is_drawn_through_the_shape_its_mask_names() {
        use telar::{
            AvailableSpace, ComponentList, Container, DrawCommand, LayerMask, compute_layout,
            reset_layout_runtime,
        };

        let dir = std::env::temp_dir().join(format!("hogar-shell-mask-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let icon = dir.join("app.svg");
        fs::write(
            &icon,
            r##"<svg viewBox="0 0 16 16"><path fill="#ff8800" d="M0 0h16v16H0z"/></svg>"##,
        )
        .unwrap();
        let reference = icon.to_str().expect("a UTF-8 path");

        let drawn = |mask: IconMask| {
            reset_layout_runtime();
            let item = app_icon_masked(reference, 32.0, None, mask)
                .expect("it builds")
                .expect("the file resolves");
            let page = Container::new(LayoutStyle::new().width(32.0).height(32.0), vec![item])
                .expect("a page");
            let root = page.layout_node();
            let tree = ComponentList::new(page);
            compute_layout(
                root,
                AvailableSpace::Definite(32.0),
                AvailableSpace::Definite(32.0),
            )
            .expect("it lays out");
            tree.commands().to_vec()
        };
        let shape = |commands: &[DrawCommand]| -> Vec<DrawCommand> {
            let mut inside = false;
            let mut found = Vec::new();
            for command in commands {
                match command {
                    DrawCommand::PushLayer {
                        mask: LayerMask::Source,
                        ..
                    } => inside = true,
                    DrawCommand::PopLayer => inside = false,
                    DrawCommand::Rect { .. } | DrawCommand::Path { .. } if inside => {
                        found.push(command.clone())
                    }
                    _ => {}
                }
            }
            found
        };
        let paints_the_artwork = |commands: &[DrawCommand]| {
            commands
                .iter()
                .any(|command| matches!(command, DrawCommand::Path { .. }))
        };

        let plain = drawn(IconMask::None);
        assert!(shape(&plain).is_empty(), "{plain:?}");
        assert!(paints_the_artwork(&plain));

        let circle = drawn(IconMask::Circle);
        match shape(&circle).as_slice() {
            [DrawCommand::Rect { style, .. }] => assert_eq!(style.radius.top_left, 16.0),
            other => panic!("a circle is one round box: {other:?}"),
        }
        assert!(paints_the_artwork(&circle));

        let squircle = drawn(IconMask::Squircle);
        assert!(
            matches!(shape(&squircle).as_slice(), [DrawCommand::Path { .. }]),
            "{squircle:?}"
        );
        assert!(
            squircle.iter().any(|command| matches!(
                command,
                DrawCommand::PushLayer {
                    mask: LayerMask::Apply,
                    ..
                }
            )),
            "the artwork is shown through it"
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_symbolic_icon_is_never_cut() {
        assert!(is_symbolic("network-wireless-symbolic"));
        assert!(is_symbolic("/usr/share/icons/a/battery-050-symbolic.svg"));
        assert!(!is_symbolic("org.mozilla.firefox"));
        assert!(!is_symbolic("/opt/app/icon.png"));
    }
}
