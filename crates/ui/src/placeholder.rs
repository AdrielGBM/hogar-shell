//! What the shell draws where a config names something this build does not have, or where a module failed to build; a placeholder keeps the entry's place in the error colour rather than vanishing it silently into a log nobody reads.

use std::rc::Rc;

use telar::{
    AlignItems, Color, Container, LayoutError, LayoutItem, LayoutStyle, PointerButton, RectStyle,
    SizeDimension, StyledContainer, Text, box_item,
};

use config::Variant;
use config::theme::{FontRole, NordTheme};

use crate::host::{Host, Representation};
use crate::icon::icon_view;
use crate::layout::built_once;
use crate::module::{module_foreground, open_panel};
use crate::module_shell::{ModuleShellProps, module_shell};
use crate::scale::space;

/// The glyph an unknown entry is drawn with, wherever it is drawn.
pub const GLYPH: &str = "circle-alert";

/// The window a press opens: the one the config is edited in.
const FIXED_IN: &str = "settings";

/// What an unknown entry rests on: the theme's error token, so it reads as wrong on every palette rather than as one more chip.
pub fn fill(theme: NordTheme) -> Color {
    theme.error
}

/// Whichever of the theme's two foregrounds reads over [`fill`].
pub fn ink(theme: NordTheme) -> Color {
    module_foreground(Variant::Filled, fill(theme), theme)
}

/// What pressing a placeholder does, wherever it is drawn. Opens rather than toggles: a second press on the thing that is wrong means "show me where to fix it" again, not "put the window away".
pub fn open_settings() {
    open_panel(FIXED_IN);
}

/// How big the glyph a locked screen stands in with is drawn. Large enough to read as deliberate rather than as a speck, small enough not to be the thing the eye goes to on a screen whose point is a password field.
const NEUTRAL_GLYPH: f32 = 24.0;

/// What stands where a locked screen cannot draw what the layout asked for: the glyph on the error colour, and nothing else.
///
/// No id and no reason, unlike [`placeholder`]. Both would be a line about the shell's internals in front of whoever happens to be standing at the screen, and neither is any use to them — what went wrong is in the report, which the user who can do something about it reads once they are back in (TA-8). It takes no press either, for the same reason the box below does not: on that layer nothing may act.
pub fn neutral(theme: NordTheme) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ink = ink(theme);
    let fill = fill(theme);
    let glyph = icon_view(|| GLYPH.to_string(), move || ink, NEUTRAL_GLYPH)?;
    Ok(Box::new(StyledContainer::new(
        LayoutStyle::new()
            .flex_row()
            .align_items(AlignItems::CENTER)
            .padding_all(space::md()),
        move |_| RectStyle::filled(fill, space::md()),
        vec![glyph],
    )?))
}

/// What a placeholder answers: a chip every press, a box only `alt_press`, since a box may stand where nothing may act.
#[derive(Clone, Default)]
pub struct Presses {
    pub press: Option<Rc<dyn Fn()>>,
    pub long_press: Option<Rc<dyn Fn()>>,
    pub alt_press: Option<Rc<dyn Fn(PointerButton)>>,
}

impl Presses {
    /// A press opens the settings window, for a placeholder nothing around it binds anything to.
    pub fn fixing() -> Self {
        Self {
            press: Some(Rc::new(open_settings)),
            ..Self::default()
        }
    }
}

/// What stands in for `id` as `host.representation`: a chip on a bar, and elsewhere a box saying which id, and `reason` when there is one.
pub fn placeholder(
    id: &str,
    reason: Option<&str>,
    host: &Host,
    theme: NordTheme,
    presses: Presses,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    match host.representation {
        Representation::Chip => placeholder_chip(id, host, theme, presses),
        _ => placeholder_box(id, reason, host, theme, presses.alt_press),
    }
}

/// Built on [`module_shell`] like every other chip, so it takes the size, padding, corner radius and hover of the chips beside it in every shape mode — a placeholder that sized itself would be the one chip on the bar that got the bar wrong. Along a horizontal bar it shows the glyph and the id; down a vertical one there is no length to write an id along, so it is the glyph alone in a square chip, the way a text chip shows only its glyph down one.
fn placeholder_chip(
    id: &str,
    host: &Host,
    theme: NordTheme,
    presses: Presses,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ink = ink(theme);
    let glyph = icon_view(|| GLYPH.to_string(), move || ink, host.live_icon_size())?;
    let vertical = host.is_vertical();
    let content: Box<dyn LayoutItem> = if vertical {
        glyph
    } else {
        let id = id.to_string();
        let label = Text::declaring(
            move || id.clone(),
            LayoutStyle::new(),
            move |inherited| theme.text_over(inherited, FontRole::Body, ink),
        )?;
        Box::new(Container::new(
            LayoutStyle::new()
                .flex_row()
                .align_items(AlignItems::CENTER)
                .gap(space::sm()),
            vec![glyph, box_item(label)],
        )?)
    };
    module_shell(
        ModuleShellProps::props()
            .variant(Variant::Filled)
            .accent(fill(theme))
            .radius(host.corner_radius())
            .square(vertical)
            .inset(host.follow(Host::inset))
            .vertical(vertical)
            .on_press(presses.press)
            .on_long_press(presses.long_press)
            .on_alt_press(presses.alt_press)
            .children(built_once(content))
            .build(),
    )
}

/// Takes no press, unlike the chip: it may stand where a `ReadOnly` representation was promised — on the lock screen, over the desktop — and a placeholder must not be the one thing there that *acts*. It still claims its rect, because it is painted: a press on it is the shell's rather than the window's underneath, it simply does nothing. A secondary press opens its menu where one is offered, which is never on the lock layer.
fn placeholder_box(
    id: &str,
    reason: Option<&str>,
    host: &Host,
    theme: NordTheme,
    alt_press: Option<Rc<dyn Fn(PointerButton)>>,
) -> Result<Box<dyn LayoutItem>, LayoutError> {
    let ink = ink(theme);
    let glyph = icon_view(|| GLYPH.to_string(), move || ink, 18.0)?;
    let text = |line: String, role: FontRole| {
        Text::declaring(
            move || line.clone(),
            LayoutStyle::new(),
            move |inherited| theme.text_over(inherited, role, ink),
        )
        .map(box_item)
    };
    let heading = Container::new(
        LayoutStyle::new()
            .flex_row()
            .align_items(AlignItems::CENTER)
            .gap(space::sm()),
        vec![glyph, text(id.to_string(), FontRole::Body)?],
    )?;
    let mut lines: Vec<Box<dyn LayoutItem>> = vec![Box::new(heading)];
    if let Some(reason) = reason {
        lines.push(text(reason.to_string(), FontRole::Caption)?);
    }
    let boxed = host.follow(boxed_style);
    let radius = host.shape.radius;
    let fill = fill(theme);
    Ok(Box::new(crate::layout::painted_chrome(
        StyledContainer::new(boxed.get(), move |_| RectStyle::filled(fill, radius), lines)?
            .styled_by(move || boxed.get())
            .maybe_on_alt_press(
                alt_press.map(|run| telar::Handler::from(move |button| run(button))),
            ),
        fill,
    )))
}

fn boxed_style(host: &Host) -> LayoutStyle {
    let style = LayoutStyle::new()
        .flex_column()
        .gap(space::sm())
        .padding_all(space::lg());
    let extent = host.extent();
    match host.widget_size() {
        Some(size) => {
            let extent = size.extent();
            style.width(extent.width).height(extent.height)
        }
        None if extent.width.is_finite() => style.width(extent.width),
        None => style.width(SizeDimension::Percent(1.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use telar::{
        AvailableSpace, Event, PointerButton, PointerSource, compute_layout, reset_layout_runtime,
        set_theme, track_layout,
    };

    fn host() -> Host {
        Host::chip(
            crate::host::Instance::of_module("clokc"),
            std::sync::Arc::new(config::Config::starter()),
            config::Edge::Top,
            34.0,
            fill(NordTheme::new()),
            ink(NordTheme::new()),
            None,
        )
    }

    use std::cell::RefCell;

    thread_local! {
        static OPENED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// The placeholder stands where a chip the user asked for should have been, so a press on it has to land on it: a press that fell through would click the window under the bar, and one taken without a response looks like a shell that has stopped listening.
    #[test]
    fn a_press_on_a_placeholder_opens_the_settings_window() {
        reset_layout_runtime();
        set_theme(NordTheme::new());
        crate::module::set_panel_opener(|panel| {
            OPENED.with(|opened| opened.borrow_mut().push(panel.to_string()))
        });
        let mut chip = placeholder_chip("clokc", &host(), NordTheme::new(), Presses::fixing())
            .expect("the chip builds");
        let rect = track_layout(chip.layout_node()).expect("the chip registers its rect");
        compute_layout(
            chip.layout_node(),
            AvailableSpace::Definite(200.0),
            AvailableSpace::Definite(34.0),
        )
        .expect("the chip lays out");

        let centre = rect.get();
        let (x, y) = (
            f64::from(centre.width / 2.0),
            f64::from(centre.height / 2.0),
        );
        chip.on_event(&Event::PointerPressed {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
        });
        chip.on_event(&Event::PointerReleased {
            x,
            y,
            button: PointerButton::Primary,
            source: PointerSource::Mouse,
        });

        assert_eq!(
            OPENED.with(|opened| opened.borrow().clone()),
            [FIXED_IN],
            "pressing the placeholder must open the window the config is edited in, once"
        );
    }
}
