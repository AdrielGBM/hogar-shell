//! Everything the shell opens over its layout, as a node inside a layer window rather than a surface of its own (DEC-9).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use telar::focus::FocusId;
use telar::{
    Component, Container, DismissRegistration, Event, EventResult, LayoutItem, LayoutStyle, NodeId,
    ReactiveList, ReadSignal, Rect, RectStyle, RenderNode, RwSignal, Shadow, SizeDimension,
    StyledContainer, Transition, box_item, exits_in_flight, focus, on_cleanup, signal,
    track_layout,
};

use config::fingerprint::{Fingerprint, Reload, Stamp};
use config::{Config, Edge, ResolvedShape};
use layout::LayerKind;
use platform_wayland::{KeyboardMode, timeout};
use ui::chrome::Chrome;
use ui::descriptor::Built;
use ui::scale::elevation;

use crate::layer_window::{Concealment, Demand, Demands, Hold, Holder, Screen, WindowKey};
use crate::rects::Node;

pub const DEFAULT_GAP: f32 = 8.0;

#[derive(Clone)]
pub struct Anchor {
    pub output: Option<String>,
    pub layer: LayerKind,
    pub edge: Edge,
    pub rect: Rect,
    /// The anchor's own area's chrome, so a drawer rounds and breathes like the bar it hangs off.
    pub chrome: Chrome,
    pub gap: f32,
}

#[derive(Clone)]
pub enum Place {
    Beside(Anchor),
    /// Beside an anchor on no edge: below it or above it, whichever [`hanging`] picks for the height the content is laid out at. Its anchor's `edge` is not read.
    Hanging(Anchor),
    /// The whole window its anchor is drawn in, for content that works on the anchored thing itself as well as beside it: a popover and the handles it puts on the item it customizes.
    Over(Anchor),
    Centered,
    /// Pinned to `anchor` of the box `within` names, moved by `offset` and kept inside it: the launcher where a stack says it opens.
    Pinned {
        within: layout::Within,
        anchor: layout::Anchor,
        offset: layout::Offset,
    },
    Docked {
        edge: Edge,
        thickness: f32,
    },
    Owned(Owned),
    Whole,
}

impl Place {
    fn anchor(&self) -> Option<&Anchor> {
        match self {
            Place::Beside(anchor) | Place::Hanging(anchor) | Place::Over(anchor) => Some(anchor),
            _ => None,
        }
    }

    /// How content placed here arrives: out of the edge it hangs off, or faded in where which side that is waits on its size.
    pub fn motion(&self) -> Motion {
        match self {
            Place::Beside(anchor) => Motion::Slide(anchor.edge),
            _ => Motion::Fade,
        }
    }

    pub(crate) fn output(&self) -> Option<String> {
        self.home().and_then(|(output, _)| output)
    }

    fn home(&self) -> Option<(Option<String>, LayerKind)> {
        match self {
            Place::Beside(anchor) | Place::Hanging(anchor) | Place::Over(anchor) => {
                Some((anchor.output.clone(), anchor.layer))
            }
            Place::Owned(owned) => Some((owned.output.clone(), owned.layer)),
            _ => None,
        }
    }
}

/// What an instance opens in the window of the layer it sits on: the box `rect` answers for the usable area, read again whenever anything it reads moves.
#[derive(Clone)]
pub struct Owned {
    pub output: Option<String>,
    pub layer: LayerKind,
    pub rect: Rc<dyn Fn(Rect) -> Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    None,
    Fade,
    Slide(Edge),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    /// One at a time, and a standing window closes it: a drawer claims the whole output to hear a press outside it, so a window opened under one would be dismissed by the first press near it. A transient opened from inside one is its child, and leaves it open.
    Drawer,
    Standing,
    Free,
}

pub type Content = Rc<dyn Fn(&Chrome) -> Built>;

#[derive(Clone)]
pub struct Spec {
    pub id: String,
    pub slot: Slot,
    pub place: Place,
    /// The screen an unanchored transient opens on; `None` is the focused one.
    pub output: Option<String>,
    pub keyboard: KeyboardMode,
    /// The window claims the whole output while it is up, which is how a press outside reaches the shell at all.
    pub dismiss_on_outside: bool,
    pub motion: Motion,
    pub content: Content,
    pub on_close: Option<Rc<dyn Fn()>>,
    /// The shadow the content casts, read each time the transient moves so a cut around it leaves room for it.
    pub shadow: Rc<dyn Fn() -> Option<Shadow>>,
    /// The instance it was opened from, whose area stays on screen while it is up ([`holds`]).
    pub from: Option<Node>,
    /// The area drawn inside it: what an instance there opens is its child, kept open beside it and closed with it.
    pub holding: Option<Node>,
}

impl Spec {
    pub fn new(id: impl Into<String>, place: Place, content: Content) -> Self {
        Self {
            id: id.into(),
            slot: Slot::Free,
            place,
            output: None,
            keyboard: KeyboardMode::None,
            dismiss_on_outside: false,
            motion: Motion::None,
            content,
            on_close: None,
            shadow: Rc::new(|| None),
            from: None,
            holding: None,
        }
    }

    pub fn from(mut self, from: Option<Node>) -> Self {
        self.from = from;
        self
    }

    pub fn holding(mut self, area: Node) -> Self {
        self.holding = Some(area);
        self
    }

    pub fn slot(mut self, slot: Slot) -> Self {
        self.slot = slot;
        self
    }

    pub fn output(mut self, output: Option<String>) -> Self {
        self.output = output;
        self
    }

    pub fn keyboard(mut self, keyboard: KeyboardMode) -> Self {
        self.keyboard = keyboard;
        self
    }

    pub fn dismiss_on_outside(mut self) -> Self {
        self.dismiss_on_outside = true;
        self
    }

    pub fn motion(mut self, motion: Motion) -> Self {
        self.motion = motion;
        self
    }

    pub fn shadow(mut self, shadow: impl Fn() -> Option<Shadow> + 'static) -> Self {
        self.shadow = Rc::new(shadow);
        self
    }

    pub fn on_close(mut self, on_close: impl Fn() + 'static) -> Self {
        self.on_close = Some(Rc::new(on_close));
        self
    }
}

pub struct Entry {
    spec: Spec,
    serial: u64,
    window: WindowKey,
    /// The open transient it was opened from inside of ([`Spec::holding`]).
    parent: Option<String>,
    closing: Cell<bool>,
    /// Created by the row, and flipped by the registry from outside the tree.
    shown: RefCell<Option<RwSignal<bool>>>,
    builds: RefCell<Option<RwSignal<u64>>>,
    extent: Cell<Option<RwSignal<Option<Rect>>>>,
    stamp: RefCell<Stamp>,
    rebuilt: Cell<u64>,
    /// Given up the moment the transient closes rather than when its exit ends, so Esc and the keyboard go back at once.
    claims: RefCell<Option<(Demand, DismissRegistration)>>,
    hold: RefCell<Option<Hold>>,
    /// The control inside it that last took its window's focus, seen as an event or a build inside it moved the focus there.
    focused: Cell<Option<FocusId>>,
}

impl Entry {
    pub fn id(&self) -> &str {
        &self.spec.id
    }

    fn is_open(&self) -> bool {
        !self.closing.get()
    }

    fn holds_focus(&self) -> bool {
        self.focused.get().is_some_and(focus::is_focused)
    }

    fn follow_focus(&self, before: Option<FocusId>) {
        let now = focus::current();
        if now != before {
            self.focused.set(now);
        }
    }
}

#[derive(Default)]
struct Registry {
    entries: Vec<Rc<Entry>>,
    sinks: Vec<(WindowKey, RwSignal<Vec<Rc<Entry>>>)>,
    /// How many exits each window reported in flight when it last looked, which is what says whether a closing transient can go at once.
    exits: Vec<(WindowKey, usize)>,
    holder: Option<Holder>,
    draining: Vec<(WindowKey, Hold, std::time::Instant)>,
    serial: u64,
}

type Hidden = dyn Fn(Option<&str>, LayerKind) -> bool;

thread_local! {
    static REGISTRY: RefCell<Registry> = RefCell::new(Registry::default());
    static HIDDEN: RefCell<Option<Box<Hidden>>> = const { RefCell::new(None) };
    static OPENINGS: RwSignal<u64> = telar::detached(|| signal(0));
}

pub fn install(holder: Holder) {
    REGISTRY.with(|registry| registry.borrow_mut().holder = Some(holder));
}

/// How the registry learns that a layer is out of sight on an output, so what hangs off it opens in the overlay window instead.
pub fn set_hidden_layers(hidden: impl Fn(Option<&str>, LayerKind) -> bool + 'static) {
    HIDDEN.with(|slot| *slot.borrow_mut() = Some(Box::new(hidden)));
}

fn layer_hidden(output: Option<&str>, layer: LayerKind) -> bool {
    HIDDEN.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|hidden| hidden(output, layer))
    })
}

pub fn focused_output() -> Option<String> {
    let dir = services::hyprland::socket_dir()?;
    services::hyprland::focused_monitor(&dir)
}

fn route(spec: &Spec, keys: &[WindowKey]) -> WindowKey {
    if let Some((output, layer)) = spec.place.home() {
        let layer = match layer_hidden(output.as_deref(), layer) {
            true => LayerKind::Overlay,
            false => layer,
        };
        return WindowKey { output, layer };
    }
    let wanted = spec.output.clone().or_else(focused_output);
    let known = |output: &Option<String>| keys.iter().any(|key| key.output == *output);
    let output = match known(&wanted) {
        true => wanted,
        false => keys
            .iter()
            .find(|key| key.layer == LayerKind::Overlay)
            .map(|key| key.output.clone())
            .unwrap_or(wanted),
    };
    WindowKey {
        output,
        layer: LayerKind::Overlay,
    }
}

pub fn hold(output: Option<&str>, layer: LayerKind) -> Option<Hold> {
    let key = WindowKey {
        output: output.map(str::to_string),
        layer,
    };
    REGISTRY.with(|registry| registry.borrow().holder.as_ref()?.hold(&key))
}

/// What the window of `layer` on `output` asks of the compositor, for whatever asks it for more without being built into it: an edit mode raising the window it edits, or taking the keyboard for it.
pub fn demands(output: Option<&str>, layer: LayerKind) -> Option<Rc<Demands>> {
    let key = WindowKey {
        output: output.map(str::to_string),
        layer,
    };
    REGISTRY.with(|registry| registry.borrow().holder.as_ref()?.demands(&key))
}

/// Sets the areas of the window of `layer` on `output` aside for as long as the token lives: an edit mode drawing them in the overlay window instead, where the compositor cannot raise that window (TA-4, R-6). `None` where that window is not open.
pub fn conceal(output: Option<&str>, layer: LayerKind) -> Option<Concealment> {
    let key = WindowKey {
        output: output.map(str::to_string),
        layer,
    };
    REGISTRY.with(|registry| registry.borrow().holder.as_ref()?.conceal(&key))
}

/// Waiting out `exit` before looking is what makes the answer independent of which of two listeners to the same source ran first: the one dropping the hold, or the one starting the exit.
pub fn release(hold: Hold, output: Option<&str>, layer: LayerKind, exit: std::time::Duration) {
    let window = WindowKey {
        output: output.map(str::to_string),
        layer,
    };
    let due = std::time::Instant::now() + exit;
    REGISTRY.with(|registry| {
        registry
            .borrow_mut()
            .draining
            .push((window.clone(), hold, due))
    });
    timeout(exit, move || settle(&window));
}

pub fn open(spec: Spec) {
    let parent = parent_of(&spec);
    if matches!(spec.slot, Slot::Drawer | Slot::Standing) {
        let kept = lineage(parent.as_deref());
        for drawer in drawers().iter().filter(|drawer| !kept.contains(drawer)) {
            close(drawer);
        }
    }
    close(&spec.id);
    let parent = parent.filter(|parent| is_open(parent));
    let (entry, publish) = REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        let keys = registry
            .holder
            .as_ref()
            .map(Holder::keys)
            .unwrap_or_default();
        let window = route(&spec, &keys);
        let hold = registry
            .holder
            .as_ref()
            .and_then(|holder| holder.hold(&window));
        registry.serial += 1;
        let entry = Rc::new(Entry {
            serial: registry.serial,
            window: window.clone(),
            parent,
            closing: Cell::new(false),
            shown: RefCell::new(None),
            builds: RefCell::new(None),
            extent: Cell::new(None),
            stamp: RefCell::new(Stamp::default()),
            rebuilt: Cell::new(0),
            hold: RefCell::new(hold),
            claims: RefCell::new(None),
            focused: Cell::new(None),
            spec,
        });
        registry.entries.push(Rc::clone(&entry));
        (entry, registry.publication(&window))
    });
    tracing::debug!(id = entry.id(), window = ?entry.window, "transient opened");
    deliver(publish);
    opened_or_closed();
}

/// The open transient holding the area `spec` is opened from, which makes it that transient's child.
fn parent_of(spec: &Spec) -> Option<String> {
    let from = spec.from.as_ref()?;
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .rfind(|entry| {
                entry.is_open()
                    && entry.id() != spec.id
                    && entry.spec.holding.as_ref().is_some_and(|area| {
                        from.is_in(area.output.as_deref(), area.layer, &area.area)
                    })
            })
            .map(|entry| entry.id().to_string())
    })
}

/// The open transient `id` and every one it is a child of, nearest first.
fn lineage(id: Option<&str>) -> Vec<String> {
    let mut line: Vec<String> = Vec::new();
    let mut at = id.map(str::to_string);
    while let Some(id) = at.filter(|id| !line.contains(id)) {
        at = REGISTRY.with(|registry| {
            registry
                .borrow()
                .entries
                .iter()
                .find(|entry| entry.id() == id && entry.is_open())
                .and_then(|entry| entry.parent.clone())
        });
        line.push(id);
    }
    line
}

fn children_of(id: &str) -> Vec<String> {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .filter(|entry| entry.is_open() && entry.parent.as_deref() == Some(id))
            .map(|entry| entry.id().to_string())
            .collect()
    })
}

pub fn toggle(spec: Spec) {
    if is_open(&spec.id) {
        close(&spec.id);
        return;
    }
    open(spec);
}

pub fn is_open(id: &str) -> bool {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .any(|entry| entry.id() == id && entry.is_open())
    })
}

/// Whether an open transient other than `except` takes the keyboard: what the shortcuts of the one that is `except` stand aside for, since the keys are that other one's while it is up. One that holds the keyboard whenever it is up always does; one that takes it on demand does only while a control inside it holds the focus of the window `except` is drawn in, since the compositor gives the keys of another window to that window alone.
pub fn takes_keyboard_besides(except: &str) -> bool {
    let open: Vec<Rc<Entry>> = REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .filter(|entry| entry.is_open())
            .cloned()
            .collect()
    });
    let window = open
        .iter()
        .find(|entry| entry.id() == except)
        .map(|entry| &entry.window);
    open.iter()
        .filter(|entry| entry.id() != except)
        .any(|entry| match entry.spec.keyboard {
            KeyboardMode::None => false,
            KeyboardMode::Exclusive => true,
            KeyboardMode::OnDemand => Some(&entry.window) == window && entry.holds_focus(),
        })
}

/// The window the open transient `id` is drawn in: its anchor's, or an overlay window.
pub fn drawn_in(id: &str) -> Option<WindowKey> {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .find(|entry| entry.id() == id && entry.is_open())
            .map(|entry| entry.window.clone())
    })
}

#[cfg(test)]
pub(crate) fn place_of(id: &str) -> Option<Place> {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .find(|entry| entry.id() == id && entry.is_open())
            .map(|entry| entry.spec.place.clone())
    })
}

/// Where the open transient `id` rests once laid out.
pub fn rect_of(id: &str) -> Option<Rect> {
    let extent = REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .find(|entry| entry.id() == id && entry.is_open())
            .and_then(|entry| entry.extent.get())
    })?;
    extent.get()
}

pub fn drawer_is_open(id: &str) -> bool {
    drawers().iter().any(|drawer| drawer == id)
}

fn drawers() -> Vec<String> {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .filter(|entry| entry.spec.slot == Slot::Drawer && entry.is_open())
            .map(|entry| entry.id().to_string())
            .collect()
    })
}

pub fn close_drawer() {
    for drawer in drawers() {
        close(&drawer);
    }
}

pub fn open_ids() -> Vec<String> {
    let mut ids: Vec<String> = REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .filter(|entry| entry.is_open())
            .map(|entry| entry.id().to_string())
            .collect()
    });
    ids.sort();
    ids
}

pub fn close(id: &str) {
    let closing: Vec<Rc<Entry>> = REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .filter(|entry| entry.id() == id && entry.is_open())
            .cloned()
            .collect()
    });
    for entry in &closing {
        entry.closing.set(true);
    }
    for child in children_of(id) {
        close(&child);
    }
    let any = !closing.is_empty();
    for entry in closing {
        let claims = entry.claims.borrow_mut().take();
        drop(claims);
        if let Some(on_close) = entry.spec.on_close.clone() {
            on_close();
        }
        let shown = *entry.shown.borrow();
        match shown.filter(RwSignal::is_alive) {
            Some(shown) => {
                shown.set(false);
                let window = entry.window.clone();
                timeout(std::time::Duration::ZERO, move || settle(&window));
            }
            None => forget(&entry),
        }
    }
    if any {
        opened_or_closed();
    }
}

/// Whether a transient opened from one of `area`'s instances is up, which keeps an autohidden bar on screen. Reactive.
pub fn holds(area: &Node) -> bool {
    OPENINGS.with(|openings| openings.with(|_| ()));
    REGISTRY.with(|registry| {
        registry.borrow().entries.iter().any(|entry| {
            entry.is_open()
                && entry
                    .spec
                    .from
                    .as_ref()
                    .is_some_and(|from| from.is_in(area.output.as_deref(), area.layer, &area.area))
        })
    })
}

fn opened_or_closed() {
    OPENINGS.with(|openings| openings.update(|n| *n = n.wrapping_add(1)));
}

pub fn close_all() {
    let entries = REGISTRY.with(|registry| std::mem::take(&mut registry.borrow_mut().entries));
    for entry in &entries {
        entry.closing.set(true);
        entry.hold.borrow_mut().take();
    }
    let publish = REGISTRY.with(|registry| registry.borrow().publish_all());
    deliver(publish);
    opened_or_closed();
}

/// Forgets every transient routed to a window that is gone — an output unplugged under it — so it neither keeps its slot nor holds a window nothing draws.
pub(crate) fn prune(live: &[WindowKey]) {
    let orphans: Vec<Rc<Entry>> = REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .filter(|entry| !live.contains(&entry.window))
            .cloned()
            .collect()
    });
    let any = !orphans.is_empty();
    for entry in orphans {
        entry.closing.set(true);
        let claims = entry.claims.borrow_mut().take();
        drop(claims);
        forget(&entry);
    }
    if any {
        opened_or_closed();
    }
}

/// A stamp of content, not of authorship: the settings window must not be rebuilt by the save it just made, or the caret jumps back to the start of the field being typed into.
pub fn stamp(id: &str, content: Fingerprint) {
    REGISTRY.with(|registry| {
        for entry in registry
            .borrow()
            .entries
            .iter()
            .filter(|entry| entry.id() == id && entry.is_open())
        {
            entry.stamp.borrow_mut().record(content.clone());
        }
    });
}

pub fn rebuild_all(content: &Fingerprint, reload: Reload) {
    let entries: Vec<Rc<Entry>> = REGISTRY.with(|registry| registry.borrow().entries.clone());
    for entry in entries.iter().filter(|entry| entry.is_open()) {
        let needs = entry.stamp.borrow().needs(reload, content);
        entry.stamp.borrow_mut().record(content.clone());
        if needs {
            rebuild(entry);
        }
    }
}

/// Builds every open transient again for a look that changed under the same config — the desktop's reduced motion, a derived palette — except one with a control inside it holding the focus, which is what the user is typing into or dragging: it keeps its tree, and takes the new look the next time it builds.
pub fn restyle_all() {
    let entries: Vec<Rc<Entry>> = REGISTRY.with(|registry| registry.borrow().entries.clone());
    for entry in entries
        .iter()
        .filter(|entry| entry.is_open() && !entry.holds_focus())
    {
        rebuild(entry);
    }
}

fn rebuild(entry: &Entry) {
    entry.rebuilt.set(entry.rebuilt.get() + 1);
    let builds = *entry.builds.borrow();
    if let Some(builds) = builds.filter(RwSignal::is_alive) {
        builds.update(|n| *n = n.wrapping_add(1));
    }
}

pub fn rebuilds(id: &str) -> Option<u64> {
    REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .find(|entry| entry.id() == id && entry.is_open())
            .map(|entry| entry.rebuilt.get())
    })
}

fn settle(window: &WindowKey) {
    let exits = REGISTRY.with(|registry| {
        registry
            .borrow()
            .exits
            .iter()
            .find(|(key, _)| key == window)
            .map_or(0, |(_, exits)| *exits)
    });
    if exits > 0 {
        return;
    }
    let drained: Vec<Hold> = REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        let (done, kept) = std::mem::take(&mut registry.draining)
            .into_iter()
            .partition(|(key, _, due)| key == window && *due <= std::time::Instant::now());
        registry.draining = kept;
        done.into_iter().map(|(_, hold, _)| hold).collect()
    });
    drop(drained);
    let closed: Vec<Rc<Entry>> = REGISTRY.with(|registry| {
        registry
            .borrow()
            .entries
            .iter()
            .filter(|entry| entry.window == *window && !entry.is_open())
            .cloned()
            .collect()
    });
    for entry in closed {
        forget(&entry);
    }
}

fn forget(entry: &Rc<Entry>) {
    let publish = REGISTRY.with(|registry| {
        let mut registry = registry.borrow_mut();
        registry.entries.retain(|held| !Rc::ptr_eq(held, entry));
        registry.publication(&entry.window)
    });
    entry.hold.borrow_mut().take();
    deliver(publish);
}

type Publication = Vec<(RwSignal<Vec<Rc<Entry>>>, Vec<Rc<Entry>>)>;

impl Registry {
    fn routed_to(&self, window: &WindowKey) -> Vec<Rc<Entry>> {
        self.entries
            .iter()
            .filter(|entry| entry.window == *window)
            .cloned()
            .collect()
    }

    fn publication(&mut self, window: &WindowKey) -> Publication {
        self.sinks.retain(|(_, sink)| sink.is_alive());
        self.sinks
            .iter()
            .filter(|(key, _)| key == window)
            .map(|(_, sink)| (*sink, self.routed_to(window)))
            .collect()
    }

    fn publish_all(&self) -> Publication {
        self.sinks
            .iter()
            .filter(|(_, sink)| sink.is_alive())
            .map(|(key, sink)| (*sink, self.routed_to(key)))
            .collect()
    }
}

/// Writes outside the registry's borrow: a write runs effects, and an effect may open or close a transient.
fn deliver(publish: Publication) {
    for (sink, entries) in publish {
        sink.set(entries);
    }
}

#[derive(Clone)]
pub(crate) struct Frame {
    pub(crate) screen: ReadSignal<Screen>,
    pub(crate) demands: Rc<Demands>,
}

pub(crate) fn layer(key: WindowKey, frame: Frame) -> Built {
    let entries = signal(REGISTRY.with(|registry| registry.borrow().routed_to(&key)));
    REGISTRY.with(|registry| registry.borrow_mut().sinks.push((key.clone(), entries)));

    let exits = exits_in_flight();
    let watched = key.clone();
    telar::effect(move || {
        let in_flight = exits.get();
        REGISTRY.with(|registry| {
            let mut registry = registry.borrow_mut();
            match registry.exits.iter_mut().find(|(key, _)| *key == watched) {
                Some((_, held)) => *held = in_flight,
                None => registry.exits.push((watched.clone(), in_flight)),
            }
        });
        if in_flight == 0 {
            let window = watched.clone();
            timeout(std::time::Duration::ZERO, move || settle(&window));
        }
    });

    let list = ReactiveList::with_style(
        whole(),
        move || entries.get(),
        |entry: &Rc<Entry>| entry.serial,
        move |entry: Rc<Entry>| row(entry, frame.clone()),
    )?;
    Ok(Box::new(passthrough(whole(), vec![Box::new(list)])?))
}

/// A box that paints nothing and takes nothing from the pointer, so what is drawn under it still answers where nothing in it does. Every full-window box in this layer is one: dispatch stops at the first sibling that covers a point, wanted or not.
fn passthrough(
    style: LayoutStyle,
    children: Vec<Box<dyn LayoutItem>>,
) -> Result<StyledContainer, telar::LayoutError> {
    Ok(StyledContainer::new(style, |_| RectStyle::default(), children)?.input_transparent())
}

fn whole() -> LayoutStyle {
    LayoutStyle::new()
        .absolute()
        .inset_start(0.0)
        .inset_top(0.0)
        .width(SizeDimension::Percent(1.0))
        .height(SizeDimension::Percent(1.0))
}

fn row(entry: Rc<Entry>, frame: Frame) -> Built {
    let shown = signal(false);
    let builds = signal(0u64);
    *entry.shown.borrow_mut() = Some(shown);
    *entry.builds.borrow_mut() = Some(builds);

    let config = config::config_for(entry.window.output.as_deref());
    let transition = transition(entry.spec.motion, &config);
    let built = Rc::clone(&entry);
    let extent = signal(None);
    entry.extent.set(Some(extent));
    let arriving = arrival(shown, transition);
    let presence = telar::Presence::with_style(
        whole(),
        move || shown.get(),
        transition,
        move || placed(&built, &frame, builds, extent),
    )?;
    if entry.is_open() {
        shown.set(true);
    }
    let shadow = Rc::clone(&entry.spec.shadow);
    Ok(Box::new(Contained::new(
        Box::new(presence),
        entry,
        move || {
            let moving = arriving() || !shown.get();
            cut_to(extent.get(), moving, shadow())
        },
    )))
}

/// The box a transient that is `moving` is cut to: where it rests, widened by the reach of the `shadow` it casts so the slide does not cut it, and no cut at all once it is still.
fn cut_to(extent: Option<Rect>, moving: bool, shadow: Option<Shadow>) -> Option<Rect> {
    let reach = shadow.map_or(0.0, elevation::reach);
    extent.filter(|_| moving).map(|rect| {
        Rect::new(
            rect.x - reach,
            rect.y - reach,
            rect.width + 2.0 * reach,
            rect.height + 2.0 * reach,
        )
    })
}

/// Whether the transient is still on its way in: from the moment it is shown until a tween of the transition's length has run, so a slide's travel is cut only while it is moving. A transition with no tween is never on its way.
fn arrival(shown: RwSignal<bool>, transition: Transition) -> impl Fn() -> bool + 'static {
    let animates = !transition.duration().is_zero();
    let progress = animates.then(|| {
        let tween = telar::motion::tween(transition.duration(), telar::motion::Easing::Linear);
        let progress = telar::motion::Animated::new(0.0f32, tween);
        telar::effect(move || progress.retarget(if shown.get() { 1.0 } else { 0.0 }));
        progress
    });
    move || progress.is_some_and(|progress| shown.get() && progress.get() < 1.0)
}

/// `inner` cut to the box `bounds` says while it says one, and drawn whole while it does not: a transition that slides its child travels past where the child rests, and the paint of that travel is damage outside the box it ends in.
struct Contained {
    inner: Box<dyn LayoutItem>,
    entry: Rc<Entry>,
    bounds: Box<dyn Fn() -> Option<Rect>>,
}

impl Contained {
    fn new(
        inner: Box<dyn LayoutItem>,
        entry: Rc<Entry>,
        bounds: impl Fn() -> Option<Rect> + 'static,
    ) -> Self {
        Self {
            inner,
            entry,
            bounds: Box::new(bounds),
        }
    }
}

impl Component for Contained {
    fn view(&self) -> RenderNode {
        let bounds = (self.bounds)();
        let view = self.inner.view();
        match bounds {
            Some(rect) => RenderNode::clip(rect, telar::BorderRadius::default(), [view]),
            None => view,
        }
    }

    fn on_event(&mut self, event: &Event) -> EventResult {
        let before = focus::current();
        let answered = self.inner.on_event(event);
        self.entry.follow_focus(before);
        answered
    }

    fn debug_name(&self) -> &'static str {
        "Contained"
    }
}

impl LayoutItem for Contained {
    fn layout_node(&self) -> NodeId {
        self.inner.layout_node()
    }

    fn occludes(&self) -> bool {
        self.inner.occludes()
    }
}

fn transition(motion: Motion, config: &Config) -> Transition {
    let tween = config.animation.panel_tween();
    match motion {
        Motion::None => Transition::fade(telar::motion::tween(
            std::time::Duration::ZERO,
            telar::motion::Easing::Linear,
        )),
        Motion::Fade => Transition::fade(tween),
        Motion::Slide(edge) => config
            .animation
            .slide_or_fade(slide_from(edge), 24.0, tween),
    }
}

fn slide_from(edge: Edge) -> telar::Edge {
    match edge {
        Edge::Top => telar::Edge::Top,
        Edge::Bottom => telar::Edge::Bottom,
        Edge::Left => telar::Edge::Left,
        Edge::Right => telar::Edge::Right,
    }
}

fn placed(
    entry: &Rc<Entry>,
    frame: &Frame,
    builds: RwSignal<u64>,
    extent: RwSignal<Option<Rect>>,
) -> Built {
    let spec = &entry.spec;
    let id = spec.id.clone();
    *entry.claims.borrow_mut() = Some((
        frame.demands.keyboard(spec.keyboard),
        DismissRegistration::new(move || close(&id)),
    ));
    let claimed = Rc::clone(entry);
    on_cleanup(move || drop(claimed.claims.borrow_mut().take()));

    let content = content(entry, builds, fill_of(&spec.place))?;
    let laid = content.layout_node();
    let positioned = position(&spec.place, content, frame.screen)?;
    follow_extent(laid, spec.place.clone(), frame.screen, extent);
    if !spec.dismiss_on_outside {
        return Ok(Box::new(passthrough(whole(), vec![positioned])?));
    }
    // Plain containers, which draw nothing: a painted box the size of the window, even an empty one, is damage the size of the window every time a drawer opens or closes.
    let id = spec.id.clone();
    let outside = Container::new(whole(), Vec::new())?.on_press(move || close(&id));
    Ok(Box::new(Container::new(
        whole(),
        vec![Box::new(outside), positioned],
    )?))
}

/// A whole-screen transient is given the screen to lay out in, and an owned one the box its rect says, so what either sizes as a share of its parent is a share of that; every other place sizes to what it holds.
fn fill_of(place: &Place) -> LayoutStyle {
    match place {
        Place::Whole => whole(),
        Place::Owned(_) => ui::layout::fill(),
        _ => LayoutStyle::new(),
    }
}

fn content(entry: &Rc<Entry>, builds: RwSignal<u64>, style: LayoutStyle) -> Built {
    let built = Rc::clone(entry);
    let list = ReactiveList::with_style(
        style,
        move || vec![builds.get()],
        |build: &u64| *build,
        move |_| {
            let chrome = chrome_of(&built);
            chrome.provide();
            let before = focus::current();
            let content = (built.spec.content)(&chrome);
            built.follow_focus(before);
            content
        },
    )?;
    Ok(Box::new(list))
}

fn chrome_of(entry: &Entry) -> Chrome {
    let output = entry.window.output.clone();
    let config = config::config_for(output.as_deref());
    match entry.spec.place.anchor() {
        Some(anchor) => Chrome::new(config, anchor.chrome.shape, output),
        None => Chrome::global(config, output),
    }
}

/// Keeps `extent` at where `place` leaves the content at `node`, if it is laid out: one that is not has no extent to cut to, which only costs the slide its cut.
fn follow_extent(
    node: NodeId,
    place: Place,
    screen: ReadSignal<Screen>,
    extent: RwSignal<Option<Rect>>,
) {
    if let Some(laid) = track_layout(node) {
        telar::effect(move || {
            let now = Some(settled(&place, laid.get(), screen.get()));
            if extent.peek() != now {
                extent.set(now);
            }
        });
    }
}

/// The box `place` leaves content laid out as `laid` in, where it ends up: a place that moves its content after layout says where, and every other leaves it where layout put it.
fn settled(place: &Place, laid: Rect, screen: Screen) -> Rect {
    match place {
        Place::Pinned {
            within,
            anchor,
            offset,
        } => crate::pinned::pinned(
            screen.reserved.box_of(*within, screen.size),
            *anchor,
            (laid.width, laid.height),
            *offset,
        ),
        _ => settled_in(
            place,
            laid,
            screen.reserved.box_of(layout::Within::Usable, screen.size),
        ),
    }
}

/// [`settled`] for a place that moves its content inside the `usable` box alone.
pub(crate) fn settled_in(place: &Place, laid: Rect, usable: Rect) -> Rect {
    let size = (laid.width, laid.height);
    let (x, y) = match place {
        Place::Beside(anchor) => beside(anchor, size, usable),
        Place::Hanging(anchor) => hung_off(anchor.rect, anchor.gap, size, usable),
        _ => return laid,
    };
    Rect::new(x, y, laid.width, laid.height)
}

fn position(place: &Place, content: Box<dyn LayoutItem>, screen: ReadSignal<Screen>) -> Built {
    let usable = move || {
        let screen = screen.get();
        screen.reserved.box_of(layout::Within::Usable, screen.size)
    };
    let moved = |place: Place| {
        move |laid: Rect| {
            let to = settled(&place, laid, screen.get());
            Some(telar::Transform::translate(to.x - laid.x, to.y - laid.y))
        }
    };
    match place.clone() {
        Place::Beside(_) | Place::Hanging(_) | Place::Pinned { .. } => Ok(Box::new(
            StyledContainer::new(
                LayoutStyle::new()
                    .absolute()
                    .inset_start(0.0)
                    .inset_top(0.0),
                |_| RectStyle::default(),
                vec![content],
            )?
            .with_transform(moved(place.clone())),
        )),
        Place::Centered => Ok(Box::new(
            passthrough(LayoutStyle::new(), vec![content])?.styled_by(move || {
                at(usable())
                    .flex_column()
                    .justify_content(telar::JustifyContent::CENTER)
                    .align_items(telar::AlignItems::CENTER)
            }),
        )),
        Place::Docked { edge, thickness } => Ok(Box::new(
            passthrough(
                LayoutStyle::new(),
                vec![box_item(Container::new(
                    LayoutStyle::new()
                        .width(SizeDimension::Percent(1.0))
                        .height(SizeDimension::Percent(1.0)),
                    vec![content],
                )?)],
            )?
            .styled_by(move || {
                at(docked(edge, thickness, usable(), DEFAULT_GAP))
                    .flex_column()
                    .align_items(telar::AlignItems::STRETCH)
            }),
        )),
        Place::Owned(owned) => Ok(Box::new(
            passthrough(LayoutStyle::new(), vec![content])?
                .styled_by(move || at((owned.rect)(usable()))),
        )),
        Place::Over(_) | Place::Whole => Ok(Box::new(passthrough(whole(), vec![content])?)),
    }
}

fn at(rect: Rect) -> LayoutStyle {
    LayoutStyle::new()
        .absolute()
        .inset_start(rect.x)
        .inset_top(rect.y)
        .width(rect.width)
        .height(rect.height)
}

/// A vertical anchor lines up by its top rather than its center because a transient beside a vertical bar is as tall as its content, and what the eye follows from a chip in a column is the row it is on.
pub fn beside(anchor: &Anchor, panel: (f32, f32), usable: Rect) -> (f32, f32) {
    beside_chip(anchor.edge, anchor.gap, anchor.rect, panel, usable)
}

/// Where something `panel` big opened from `owner` on no edge sits: on the side [`hanging`] picks, centered on it, and kept `gap` inside `usable` both ways.
pub(crate) fn hung_off(owner: Rect, gap: f32, panel: (f32, f32), usable: Rect) -> (f32, f32) {
    let (width, height) = panel;
    let y = match hanging(owner, usable, height) {
        Edge::Bottom => owner.y - gap - height,
        _ => owner.y + owner.height + gap,
    };
    (
        kept_inside(
            owner.x + owner.width / 2.0 - width / 2.0,
            usable.x,
            usable.width,
            width,
            gap,
        ),
        kept_inside(y, usable.y, usable.height, height, gap),
    )
}

/// The side of `owner` something `height` tall opened from it hangs off when no bar says which, as the edge a bar there would face: below it ([`Edge::Top`]) where it fits there, else above it ([`Edge::Bottom`]) where it fits there, else whichever side `usable` has more room on.
pub fn hanging(owner: Rect, usable: Rect, height: f32) -> Edge {
    let needs = height + 2.0 * DEFAULT_GAP;
    let below = usable.y + usable.height - (owner.y + owner.height);
    let above = owner.y - usable.y;
    match (needs <= below, needs <= above) {
        (true, _) => Edge::Top,
        (false, true) => Edge::Bottom,
        (false, false) if below >= above => Edge::Top,
        (false, false) => Edge::Bottom,
    }
}

pub(crate) fn kept_inside(at: f32, start: f32, length: f32, extent: f32, gap: f32) -> f32 {
    let far = (start + length - extent - gap).max(start + gap);
    at.clamp(start + gap, far)
}

pub(crate) fn beside_chip(
    edge: Edge,
    gap: f32,
    chip: Rect,
    panel: (f32, f32),
    usable: Rect,
) -> (f32, f32) {
    let (width, height) = panel;
    let across = || {
        kept_inside(
            chip.x + chip.width / 2.0 - width / 2.0,
            usable.x,
            usable.width,
            width,
            gap,
        )
    };
    let down = || kept_inside(chip.y, usable.y, usable.height, height, gap);
    match edge {
        Edge::Top => (across(), chip.y + chip.height + gap),
        Edge::Bottom => (across(), chip.y - gap - height),
        Edge::Left => (chip.x + chip.width + gap, down()),
        Edge::Right => (chip.x - gap - width, down()),
    }
}

pub fn docked(edge: Edge, thickness: f32, usable: Rect, gap: f32) -> Rect {
    let inner = Rect::new(
        usable.x + gap,
        usable.y + gap,
        (usable.width - 2.0 * gap).max(0.0),
        (usable.height - 2.0 * gap).max(0.0),
    );
    let thickness = match edge.is_vertical() {
        true => thickness.min(inner.width),
        false => thickness.min(inner.height),
    };
    match edge {
        Edge::Top => Rect::new(inner.x, inner.y, inner.width, thickness),
        Edge::Bottom => Rect::new(
            inner.x,
            inner.y + inner.height - thickness,
            inner.width,
            thickness,
        ),
        Edge::Left => Rect::new(inner.x, inner.y, thickness, inner.height),
        Edge::Right => Rect::new(
            inner.x + inner.width - thickness,
            inner.y,
            thickness,
            inner.height,
        ),
    }
}

pub fn standoff(config: &Config, shape: &ResolvedShape) -> f32 {
    match config.shape.frame || shape.gap == 0 {
        true => DEFAULT_GAP,
        false => shape.gap as f32,
    }
}

pub mod chips {
    use super::*;

    #[derive(Clone)]
    pub struct Site {
        pub output: Option<String>,
        pub layer: LayerKind,
        /// The edge the chip's bar or dock hangs off; `None` for a chip on no edge, which hangs what it opens on the side [`hanging`] picks.
        pub edge: Option<Edge>,
        pub chrome: Chrome,
        pub gap: f32,
    }

    impl Site {
        /// Where a chip built under `host` is, read while it is being built: the window it is in is the one being built.
        pub fn of_host(host: &ui::host::Host) -> Self {
            let config = host.config();
            Self {
                output: host.output.clone(),
                layer: crate::layer_window::LayerWindowContext::current()
                    .map_or(LayerKind::Top, |window| window.layer),
                edge: host.axis,
                chrome: Chrome::new(
                    std::sync::Arc::clone(config),
                    host.shape,
                    host.output.clone(),
                ),
                gap: standoff(config, &host.shape),
            }
        }

        /// Beside `rect`, on the side the chip's edge faces, or for a chip on no edge on the side [`hanging`] picks once what it opens is laid out.
        pub fn beside(&self, rect: Rect) -> Place {
            let anchor = |edge| Anchor {
                output: self.output.clone(),
                layer: self.layer,
                edge,
                rect,
                chrome: self.chrome.clone(),
                gap: self.gap,
            };
            match self.edge {
                Some(edge) => Place::Beside(anchor(edge)),
                None => Place::Hanging(anchor(Edge::Top)),
            }
        }
    }

    /// A chip of the module asked for: where to hang what it opens, the instance that opens it, and where it is.
    pub struct Found {
        pub place: Place,
        pub instance: ui::host::Instance,
        pub at: Node,
    }

    /// The chip of `module` a press, `panel toggle <module>` or a keybind opens from: the pressed one, else its first on the pressed or `focused` screen, else its first anywhere, with a press naming its own instance. By module rather than by instance, because a command and a keybind name a module; it reads the chips [`crate::rects`] holds, on a bar or anywhere else.
    ///
    /// What a press opens hangs off what was pressed, whichever module that is: the chip its placement names, else the chip at its rect, else, pressed on no chip at all, off its rect on no edge.
    pub fn find(
        module: &str,
        pressed: Option<ui::module::Pressed>,
        focused: Option<&str>,
    ) -> Option<Found> {
        let chips = crate::rects::chips();
        let on = |output: Option<&str>| -> Vec<&(Node, crate::rects::Chip, Rect)> {
            chips
                .iter()
                .filter(|(_, chip, _)| chip.site.output.as_deref() == output)
                .collect()
        };
        let placed = pressed
            .as_ref()
            .and_then(|pressed| pressed.placement.as_ref())
            .and_then(|placement| placement.get::<Node>());
        let hit = pressed.as_ref().and_then(|pressed| {
            let there = on(pressed.output.as_deref());
            there
                .iter()
                .find(|(node, _, _)| Some(node) == placed)
                .or_else(|| there.iter().find(|(_, _, rect)| *rect == pressed.rect))
                .copied()
        });
        let of_module =
            |(_, chip, _): &&(Node, crate::rects::Chip, Rect)| &*chip.instance.module == module;
        let screen = pressed
            .as_ref()
            .map_or(focused, |pressed| pressed.output.as_deref());
        let (node, chip, at) = hit
            .filter(of_module)
            .or_else(|| on(screen).into_iter().find(of_module))
            .or_else(|| chips.iter().find(of_module))?;
        let (place, from) = match &pressed {
            Some(pressed) => {
                let site = hit.map_or_else(
                    || Site {
                        edge: None,
                        output: pressed.output.clone(),
                        ..chip.site.clone()
                    },
                    |(_, by, _)| by.site.clone(),
                );
                let from = hit.map(|(node, _, _)| node).or(placed).unwrap_or(node);
                (site.beside(pressed.rect), from.clone())
            }
            None => (chip.site.beside(*at), node.clone()),
        };
        Some(Found {
            place,
            instance: chip.instance.clone(),
            at: from,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn chrome() -> Chrome {
        Chrome::global(Arc::new(Config::default()), None)
    }

    fn anchor(edge: Edge, rect: Rect) -> Anchor {
        Anchor {
            output: None,
            layer: LayerKind::Top,
            edge,
            rect,
            chrome: chrome(),
            gap: 8.0,
        }
    }

    fn content() -> Content {
        Rc::new(|_: &Chrome| Ok(Box::new(Container::new(LayoutStyle::new(), vec![])?) as _))
    }

    fn spec(id: &str, slot: Slot) -> Spec {
        Spec::new(id, Place::Centered, content()).slot(slot)
    }

    const SCREEN: Rect = Rect {
        x: 0.0,
        y: 34.0,
        width: 1920.0,
        height: 1046.0,
    };

    #[test]
    fn reduced_motion_turns_a_slide_into_a_fade_on_the_same_easing() {
        let with = |reduced: config::ReducedMotion| {
            let mut config = Config::default();
            config.animation.reduced = reduced;
            config.animation.easing = "ease-in-out".to_string();
            config
        };
        let reduced = with(config::ReducedMotion::On);
        let tween = reduced.animation.panel_tween();
        assert_eq!(tween.easing, telar::motion::Easing::EaseInOut);
        for edge in Edge::ALL {
            assert_eq!(
                transition(Motion::Slide(edge), &reduced),
                Transition::fade(tween),
                "{edge:?}"
            );
        }
        assert_eq!(transition(Motion::Fade, &reduced), Transition::fade(tween));

        let moving = with(config::ReducedMotion::Off);
        let tween = moving.animation.panel_tween();
        for edge in Edge::ALL {
            assert_eq!(
                transition(Motion::Slide(edge), &moving),
                Transition::slide(slide_from(edge), 24.0, tween),
                "{edge:?}"
            );
        }
    }

    #[test]
    fn a_transient_hangs_off_its_chip_and_stays_on_screen_on_every_edge() {
        let panel = (300.0, 200.0);
        for edge in Edge::ALL {
            for along in [0.0f32, 500.0, 5000.0] {
                let chip = match edge {
                    Edge::Left => Rect::new(0.0, along.min(1040.0), 34.0, 30.0),
                    Edge::Right => Rect::new(1886.0, along.min(1040.0), 34.0, 30.0),
                    Edge::Top => Rect::new(along.min(1890.0), 0.0, 30.0, 34.0),
                    Edge::Bottom => Rect::new(along.min(1890.0), 1046.0, 30.0, 34.0),
                };
                let (x, y) = beside(&anchor(edge, chip), panel, SCREEN);
                if edge.is_vertical() {
                    assert!(
                        y >= SCREEN.y + 8.0 && y + panel.1 <= SCREEN.y + SCREEN.height - 8.0,
                        "{edge:?} at {along}: y {y} runs past the usable area"
                    );
                } else {
                    assert!(
                        x >= SCREEN.x + 8.0 && x + panel.0 <= SCREEN.x + SCREEN.width - 8.0,
                        "{edge:?} at {along}: x {x} runs past the usable area"
                    );
                }
            }
        }
    }

    #[test]
    fn a_transient_stands_off_its_chip_by_the_gap_on_the_side_its_bar_faces() {
        let chip = Rect::new(500.0, 0.0, 30.0, 34.0);
        assert_eq!(
            beside(&anchor(Edge::Top, chip), (300.0, 200.0), SCREEN).1,
            42.0
        );
        let chip = Rect::new(500.0, 1046.0, 30.0, 34.0);
        assert_eq!(
            beside(&anchor(Edge::Bottom, chip), (300.0, 200.0), SCREEN).1,
            1046.0 - 8.0 - 200.0
        );
        let chip = Rect::new(0.0, 300.0, 34.0, 30.0);
        assert_eq!(
            beside(&anchor(Edge::Left, chip), (300.0, 200.0), SCREEN),
            (42.0, 300.0)
        );
        let chip = Rect::new(1886.0, 300.0, 34.0, 30.0);
        assert_eq!(
            beside(&anchor(Edge::Right, chip), (300.0, 200.0), SCREEN).0,
            1886.0 - 8.0 - 300.0
        );
    }

    #[test]
    fn a_docked_transient_runs_the_length_of_its_edge_inside_the_usable_area() {
        let rect = docked(Edge::Right, 400.0, SCREEN, 8.0);
        assert_eq!(
            rect,
            Rect::new(1920.0 - 8.0 - 400.0, 42.0, 400.0, 1046.0 - 16.0)
        );
        let rect = docked(Edge::Bottom, 5000.0, SCREEN, 8.0);
        assert_eq!(rect.height, 1046.0 - 16.0, "never thicker than the screen");
    }

    /// DEC-9: a transient laid over its anchor's whole window is drawn in that window, as one beside it is; only an unanchored one goes to the overlay window.
    #[test]
    fn a_transient_over_its_anchor_is_drawn_in_the_anchors_window() {
        close_all();
        let over = anchor(Edge::Top, Rect::new(0.0, 0.0, 1920.0, 34.0));
        open(Spec::new("over", Place::Over(over), content()).output(Some("DP-1".into())));
        open(Spec::new("whole", Place::Whole, content()).output(Some("DP-1".into())));
        assert_eq!(
            drawn_in("over"),
            Some(WindowKey {
                output: None,
                layer: LayerKind::Top
            })
        );
        assert_eq!(
            drawn_in("whole").map(|window| window.layer),
            Some(LayerKind::Overlay)
        );
        close_all();
        assert_eq!(drawn_in("over"), None);
    }

    #[test]
    fn a_standing_window_takes_the_screen_from_the_drawer_and_from_nothing_else() {
        close_all();
        open(spec("network", Slot::Drawer));
        open(spec("mixer", Slot::Standing));
        open(spec("popout", Slot::Free));
        open(spec("launcher", Slot::Standing));
        assert_eq!(open_ids(), vec!["launcher", "mixer", "popout"]);
        close_all();
    }

    #[test]
    fn toggling_an_open_transient_closes_it_and_only_it() {
        close_all();
        open(spec("sidebar", Slot::Standing));
        open(spec("settings", Slot::Standing));
        toggle(spec("settings", Slot::Standing));
        assert_eq!(open_ids(), vec!["sidebar"]);
        close("settings");
        assert_eq!(open_ids(), vec!["sidebar"], "closing twice is a no-op");
        close_all();
        assert!(open_ids().is_empty());
    }

    #[test]
    fn a_press_on_one_of_two_identical_chips_opens_on_its_own_screen() {
        telar::reset_runtime();
        let _scope = telar::owner_scope();
        let at = Rect::new(500.0, 0.0, 30.0, 34.0);
        for output in ["DP-1", "HDMI-A-1"] {
            let site = chips::Site {
                output: Some(output.to_string()),
                layer: LayerKind::Top,
                edge: Some(Edge::Top),
                chrome: chrome(),
                gap: 8.0,
            };
            let options = toml::Table::from_iter([(
                "drawer_width".to_string(),
                toml::Value::Integer(if output == "DP-1" { 300 } else { 500 }),
            )]);
            crate::rects::track_chip(
                crate::rects::Node::area(Some(output), LayerKind::Top, &layout::AreaId::new("bar"))
                    .instance(
                        &layout::GroupId::new("end"),
                        &layout::InstanceId::new("clock"),
                    ),
                signal(at),
                crate::rects::Chip {
                    instance: ui::host::Instance::new(
                        ui::host::InstanceId::of_module("clock"),
                        "clock",
                        options,
                    ),
                    site,
                },
            );
        }
        let pressed = ui::module::Pressed {
            rect: at,
            output: Some("HDMI-A-1".into()),
            placement: None,
        };
        let found = chips::find("clock", Some(pressed), Some("DP-1")).expect("a clock chip");
        assert_eq!(found.place.output().as_deref(), Some("HDMI-A-1"));
        assert_eq!(
            found.instance.options.get("drawer_width"),
            Some(&toml::Value::Integer(500)),
            "and the options of the instance that was pressed"
        );
        let unpressed = chips::find("clock", None, Some("HDMI-A-1")).expect("a clock chip");
        assert_eq!(
            unpressed.place.output().as_deref(),
            Some("HDMI-A-1"),
            "with no press, the focused screen's chip"
        );
    }

    #[test]
    fn one_drawer_at_a_time() {
        close_all();
        open(spec("network", Slot::Drawer));
        open(spec("clock", Slot::Drawer));
        assert_eq!(open_ids(), vec!["clock"]);
        assert!(drawer_is_open("clock"));
        close_all();
    }

    #[test]
    fn closing_runs_the_openers_goodbye_once() {
        close_all();
        let said = Rc::new(Cell::new(0));
        let counter = Rc::clone(&said);
        open(spec("notes", Slot::Drawer).on_close(move || counter.set(counter.get() + 1)));
        close("notes");
        close("notes");
        assert_eq!(said.get(), 1);
        close_all();
    }

    #[test]
    fn a_moving_transient_is_cut_to_its_rest_widened_by_its_shadow_and_a_still_one_is_not() {
        let rest = Some(Rect::new(100.0, 50.0, 300.0, 200.0));
        assert_eq!(cut_to(rest, true, None), rest);
        assert_eq!(cut_to(rest, false, None), None);
        assert_eq!(cut_to(None, true, None), None);

        let shadow = elevation::shadow(3).expect("a step with a shadow");
        let reach = elevation::reach(shadow);
        assert!(reach > 0.0);
        assert_eq!(
            cut_to(rest, true, Some(shadow)),
            Some(Rect::new(
                100.0 - reach,
                50.0 - reach,
                300.0 + 2.0 * reach,
                200.0 + 2.0 * reach
            ))
        );
        assert_eq!(cut_to(rest, false, Some(shadow)), None);
    }

    #[test]
    fn an_extent_of_content_that_is_not_laid_out_is_skipped_rather_than_panicking() {
        telar::reset_runtime();
        let _scope = telar::owner_scope();
        let gone = Container::new(LayoutStyle::new(), Vec::new())
            .expect("a container")
            .layout_node();
        telar::remove_node(gone);
        let extent = signal(None);
        follow_extent(
            gone,
            Place::Centered,
            signal(Screen::default()).read_only(),
            extent,
        );
        assert_eq!(extent.get(), None);
    }

    #[test]
    fn one_open_transient_is_not_clipped_while_another_exits() {
        close_all();
        let spec1 = spec("first", Slot::Free).motion(Motion::Fade);
        let spec2 = spec("second", Slot::Free).motion(Motion::Slide(Edge::Top));
        open(spec1);
        open(spec2);
        assert_eq!(open_ids(), vec!["first", "second"]);
        close("second");
        assert_eq!(open_ids(), vec!["first"]);
        close_all();
    }

    fn entry_of(id: &str) -> Rc<Entry> {
        REGISTRY.with(|registry| {
            registry
                .borrow()
                .entries
                .iter()
                .find(|entry| entry.id() == id)
                .cloned()
                .expect("the transient is open")
        })
    }

    fn pressed_at((x, y): (f64, f64)) -> [Event; 2] {
        let button = telar::PointerButton::Primary;
        [
            Event::PointerPressed {
                x,
                y,
                button,
                source: telar::PointerSource::Mouse,
            },
            Event::PointerReleased {
                x,
                y,
                button,
                source: telar::PointerSource::Mouse,
            },
        ]
    }

    fn focusable_in(entry: Rc<Entry>) -> Contained {
        let control = StyledContainer::new(
            LayoutStyle::new().width(40.0).height(20.0),
            |_| RectStyle::default(),
            Vec::new(),
        )
        .expect("a control")
        .control(telar::Role::Button)
        .on_press(|| {});
        let page = Container::new(
            LayoutStyle::new().width(200.0).height(100.0),
            vec![Box::new(control)],
        )
        .expect("a page");
        let node = page.layout_node();
        telar::compute_layout(
            node,
            telar::AvailableSpace::Definite(200.0),
            telar::AvailableSpace::Definite(100.0),
        )
        .expect("it lays out");
        Contained::new(Box::new(page), entry, || None)
    }

    #[test]
    fn a_restyle_builds_every_open_transient_again_but_the_one_holding_the_focus() {
        telar::reset_runtime();
        close_all();
        let scope = telar::owner_scope();
        open(spec("typing", Slot::Free).keyboard(KeyboardMode::Exclusive));
        open(spec("idle", Slot::Free));
        let mut typing = focusable_in(entry_of("typing"));
        for event in pressed_at((10.0, 10.0)) {
            typing.on_event(&event);
        }
        assert!(focus::current().is_some(), "the press focused the control");

        restyle_all();
        assert_eq!(
            rebuilds("idle"),
            Some(1),
            "an idle transient takes the new look"
        );
        assert_eq!(
            rebuilds("typing"),
            Some(0),
            "the one being typed into keeps its tree, and the caret with it"
        );

        focus::clear();
        restyle_all();
        assert_eq!(
            rebuilds("typing"),
            Some(1),
            "once nothing in it holds the focus, it takes the look too"
        );

        drop(typing);
        close_all();
        telar::dispose_owner(scope.id());
    }

    #[test]
    fn one_on_demand_takes_the_keyboard_only_while_a_control_inside_it_holds_its_windows_focus() {
        telar::reset_runtime();
        close_all();
        let scope = telar::owner_scope();
        open(spec("host", Slot::Free).keyboard(KeyboardMode::Exclusive));
        open(spec("panel", Slot::Free).keyboard(KeyboardMode::OnDemand));
        open(
            Spec::new(
                "elsewhere",
                Place::Owned(Owned {
                    output: None,
                    layer: LayerKind::Top,
                    rect: Rc::new(|usable| usable),
                }),
                content(),
            )
            .keyboard(KeyboardMode::OnDemand),
        );
        assert!(
            !takes_keyboard_besides("host"),
            "open, neither takes the host's keys"
        );

        let mut panel = focusable_in(entry_of("panel"));
        for event in pressed_at((10.0, 10.0)) {
            panel.on_event(&event);
        }
        assert!(focus::current().is_some(), "the press focused the control");
        assert!(
            takes_keyboard_besides("host"),
            "with its control focused, the keys of the window they share are the panel's"
        );
        focus::clear();
        assert!(
            !takes_keyboard_besides("host"),
            "focus gone, the keys are the host's again"
        );

        let mut elsewhere = focusable_in(entry_of("elsewhere"));
        for event in pressed_at((10.0, 10.0)) {
            elsewhere.on_event(&event);
        }
        assert!(focus::current().is_some());
        assert!(
            !takes_keyboard_besides("host"),
            "one in another window never has the keys the host's window is given"
        );

        drop((panel, elsewhere));
        close_all();
        telar::dispose_owner(scope.id());
    }
}
