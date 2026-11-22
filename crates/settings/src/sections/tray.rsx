[logic]
use crate::form::{persist, source, split_csv};
use crate::form_section::{FormSectionProps, form_section};
use crate::save_row::{SaveRowProps, save_row};
use ::config::TrayConfig;
use ::ui::form::text_row::{TextRowProps, text_row};
use ::ui::form::toggle_row::{ToggleRowProps, toggle_row};

let (config, path) = source();
let t = &config.tray;
let base = t.clone();
let enabled = signal(t.enabled);
let compact = signal(t.compact);
let recolor = signal(t.recolor);
let background = signal(t.background);
let hidden = signal(t.hidden.join(", "));

let save: std::rc::Rc<dyn Fn()> = std::rc::Rc::new({
    let (enabled, compact, recolor) = (enabled.clone(), compact.clone(), recolor.clone());
    let (background, hidden) = (background.clone(), hidden.clone());
    move || {
        let value = TrayConfig {
            enabled: enabled.peek(),
            compact: compact.peek(),
            recolor: recolor.peek(),
            background: background.peek(),
            hidden: split_csv(&hidden.peek()),
            // Map-valued, so it stays hand-edited in the TOML like `theme.colors`; carrying it through means saving here does not silently drop the user's icon substitutions.
            icon_subs: base.icon_subs.clone(),
        };
        persist(&path, "tray", &value);
    }
});

[view]
form_section title:(Reactive::of(|| telar::t!("settings.section.tray")))
    toggle_row label:(Reactive::of(|| telar::t!("settings.field.enabled"))) value:enabled
    toggle_row label:(Reactive::of(|| telar::t!("settings.field.compact"))) value:compact
    toggle_row label:(Reactive::of(|| telar::t!("settings.field.recolor"))) value:recolor
    toggle_row label:(Reactive::of(|| telar::t!("settings.field.background"))) value:background
    text_row label:(Reactive::of(|| telar::t!("settings.field.hidden"))) value:hidden placeholder:"steam_app_*"
    save_row label:(Reactive::of(|| telar::t!("settings.save.tray"))) on_press:save
