use std::rc::Rc;

use telar::{
    Container, Inherited, LayoutError, LayoutItem, LayoutStyle, Rect, SizeDimension, Text,
    TextStyle, TextWrap, measure_text, use_theme,
};

use config::Edge;
use config::theme::{FontRole, NordTheme};
use layout::templates;
use layout::{LayerKind, LayoutId};
use surfaces::reconcile;
use ui::descriptor::Built;

use crate::host;
use crate::menu_entry::MenuEntry;
use crate::mode;
use crate::session::EditError;

pub(crate) fn install() {
    host::add_strip_action((|| telar::t!("editor.template.new"), || mode::said(open())));
}

pub(crate) fn open() -> Result<(), EditError> {
    let mode = mode::required()?;
    let desktop = reconcile::desktop_now(Some(&mode.output)).ok_or_else(EditError::no_output)?;
    let at = surfaces::menu::pointer().unwrap_or((desktop.size.0 / 2.0, desktop.size.1 / 2.0));
    crate::context::show(
        &desktop,
        (LayerKind::Overlay, Edge::Top),
        Rect::new(at.0, at.1, 0.0, 0.0),
        at,
        gallery(),
    );
    Ok(())
}

pub fn gallery() -> Vec<MenuEntry> {
    templates::all()
        .iter()
        .map(|template| {
            let name = template.name().to_string();
            let (title, description) = (template.title.render(), template.description.render());
            MenuEntry::Custom {
                height: face_height(&title, &description),
                widget: Rc::new(move || face(title.clone(), description.clone())),
                act: Rc::new(move || mode::said(use_template(&name).map(drop))),
            }
        })
        .collect()
}

pub fn use_template(name: &str) -> Result<LayoutId, EditError> {
    let template = templates::named(name).map_err(|why| EditError::refused(why.message()))?;
    let made = surfaces::layouts::start(|store| {
        templates::put(store, name, None).map_err(|why| why.message())
    })
    .map_err(EditError::refused)?;
    mode::confirm(telar::t!(
        "editor.template.made",
        layout = made.as_str(),
        template = template.title.render()
    ));
    Ok(made)
}

fn face(title: String, description: String) -> Built {
    let lines: Vec<Box<dyn LayoutItem>> = vec![
        Box::new(line(title, FontRole::Body)?),
        Box::new(line(description, FontRole::Caption)?),
    ];
    Ok(Box::new(Container::new(
        LayoutStyle::new()
            .flex_column()
            .width(SizeDimension::Percent(1.0)),
        lines,
    )?))
}

fn line(said: String, role: FontRole) -> Result<Text, LayoutError> {
    Text::declaring(
        move || said.clone(),
        LayoutStyle::new().width(SizeDimension::Percent(1.0)),
        move |inherited| ink(inherited, role),
    )
}

fn ink(inherited: TextStyle, role: FontRole) -> TextStyle {
    let theme = use_theme::<NordTheme>();
    let paint = match role {
        FontRole::Caption => theme.muted,
        _ => theme.text,
    };
    theme
        .text_over(inherited, role, paint)
        .with_text_wrap(TextWrap::NoWrap)
}

/// A menu row is as tall as its menu says, so the gallery's has to say how tall its two lines stand, with the gap a row keeps above and below them.
fn face_height(title: &str, description: &str) -> f32 {
    let measured = |said: &str, role| {
        measure_text(
            said,
            None,
            f32::INFINITY,
            &ink(Inherited::initial().text, role),
        )
        .1
    };
    measured(title, FontRole::Body)
        + measured(description, FontRole::Caption)
        + 2.0 * ui::scale::space::xs()
}
