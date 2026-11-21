[logic]
use crate::icon_glyph::{icon_glyph, IconGlyphProps};
use crate::module::{DragOpen, Placement, from_chip};
use ::config::Variant;
use ::config::theme::NordTheme;
use std::cell::RefCell;
use std::rc::Rc;

/// The base container every simple module sits in: a rounded, pressable box with hover/press feedback. `Filled` overrides the resting background with a solid accent.
///
/// Every handler is optional and forwarded as one, so a chip with nothing to do answers nothing rather than answering with a no-op that reports the release handled.
///
/// The box claims its rect whatever it carries. A chip is painted chrome — its own fill in `chips` mode, and the bar or section panel it blends into in the other two — and a window's input region is the union of what it drew, not of where it happens to listen; so the pixels under a chip belong to the shell even where no handler sits on them.
pub struct Props {
    pub variant: Variant = Variant::Default,
    /// The resting background: transparent when blending into the bar, the surface token as a free-standing chip.
    #[props(into)]
    pub rest: Reactive<Color> = Reactive::Const(Color::TRANSPARENT),
    pub accent: Color = Color::TRANSPARENT,
    pub radius: f32 = 0.0,
    /// A square icon chip that scales with the bar, rather than a content-width text pill.
    pub square: bool = false,
    /// The padding around a square chip's icon, which is what makes it as wide as its bar is thick: [`crate::host::Host::inset`], followed as the chip's box changes.
    #[props(into)]
    pub inset: Reactive<f32> = Reactive::Const(0.0),
    /// Whether the chip runs down a vertical bar, where it has no length to give up.
    pub vertical: bool = false,
    /// Gives up width when the bar is short of it, instead of holding the chip's content width. Only for a chip whose label elides — otherwise it hides its own tail with nothing to say so.
    pub elastic: bool = false,
    pub on_press: Option<Rc<dyn Fn()>> = None,
    pub on_long_press: Option<Rc<dyn Fn()>> = None,
    /// A middle or secondary press, told which.
    pub on_alt_press: Option<Rc<dyn Fn(::telar::PointerButton)>> = None,
    pub on_scroll: Option<Rc<dyn Fn(f32, f32)>> = None,
    pub drag_open: Option<DragOpen> = None,
    /// Where the surface placed the chip, handed back with each of its presses and drags.
    pub placement: Option<Placement> = None,
    #[props(default)]
    pub children: Children,
}

let output = crate::host::Host::current().ok().and_then(|host| host.output.clone());
let dragged_on = output.clone();
let placement = props.placement;
let dragged_at = placement.clone();
let theme = use_theme::<NordTheme>();
let radius = props.radius;
let accent = props.accent;
let variant = props.variant;
let rest = props.rest;
let base = memo(move || crate::module::resting_fill(variant, rest.get(), accent));
let (hover, active) = match variant {
    Variant::Default => (theme.overlay, theme.overlay.darken(0.14)),
    Variant::Filled => (accent.darken(0.08), accent.darken(0.16)),
};

// A square chip stretches to the bar's thickness, and symmetric padding around a bar-proportional icon (see `Host::icon_size`) makes the other side match.
let square = props.square;
let inset = props.inset;
let inset_x = memo({
    let inset = inset.clone();
    move || if square { inset.get() } else { 8.0 }
});
let inset_y = memo(move || if square { inset.get() } else { 2.0 });

// An elastic chip needs the floor out from under it as well as the willingness to shrink: a flex item's own minimum is its content, and a label that has not been told it may elide reports the whole title as content. Only along a horizontal bar, where there is a length to give up — down a vertical one a chip's width is the bar's, and these modules show their glyph alone anyway.
let elastic = props.elastic && !props.vertical;
let shrink = if elastic { 1.0 } else { 0.0 };
let floor = if elastic {
    SizeDimension::Px(0.0)
} else {
    SizeDimension::Auto
};

// Where the chip ended up on its bar. Whatever its press opens hangs off this rather than off an end of the bar, so a drawer lands under the chip exactly as the hover popout does.
let chip = signal(Rect::default());

let pressed = chip.clone();
let press = props
    .on_press
    .map(|press| {
        let output = output.clone();
        move || {
            let chip = crate::module::Pressed { rect: pressed.get(), output: output.clone(), placement: placement.clone() };
            from_chip(chip, || press())
        }
    })
    .map(::telar::Handler::from);
let scroll = props.on_scroll.map(|f| ::telar::Handler::<fn(f32, f32)>::from(move |dx, dy| f(dx, dy)));
let long_press = props.on_long_press.map(|f| ::telar::Handler::from(move || f()));
let alt_press = props.on_alt_press.map(|f| ::telar::Handler::<fn(::telar::PointerButton)>::from(move |button| f(button)));

let dragged = chip.clone();
let drag = props.drag_open;
let origin: Rc<RefCell<Option<(f32, f32)>>> = Rc::new(RefCell::new(None));
let released = Rc::clone(&origin);
let arm = drag.is_some().then(|| {
    ::telar::Handler::from(move |x: f32, y: f32| {
        origin.borrow_mut().get_or_insert((x, y));
    })
});
let settle = drag.map(|drag| {
    ::telar::Handler::from(move |x: f32, y: f32| {
        let from = released.borrow_mut().take().unwrap_or((x, y));
        if drag.travel(from, (x, y)) >= drag.threshold {
            let chip = crate::module::Pressed { rect: dragged.get(), output: dragged_on.clone(), placement: dragged_at.clone() };
            from_chip(chip, || (drag.open)());
        }
    })
});

[view]
// Both halves of the drag sit on the pressable box itself, not on a wrapper: a child hit-tests first, so a drag armed outside it would never see the press.
row track_rect:chip align:center justify:center pad_x:$inset_x pad_y:$inset_y shrink:shrink min_width:floor fill:$base radius:radius input_opaque hover_style(fill:hover) active_style(fill:active) on_press:press on_scroll:scroll on_long_press:long_press on_alt_press:alt_press on_drag:arm on_drag_end:settle
    children props.children

[preview "Module chip" fixture:crate::preview::bar_chip]
// Wrapped in a row so the chip keeps its own width: on the preview page's column it would stretch the full width instead, which is the one shape a bar never gives it.
row
    module_shell radius:8 square:true inset:(crate::host::Host::current().expect("the fixture lays the chip out on a bar").inset()) rest:(use_theme::<::config::theme::NordTheme>().overlay)
        icon_glyph name:(Reactive::of(|| "cpu".to_string())) size:18
