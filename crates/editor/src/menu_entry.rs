use std::rc::Rc;

use telar::{Children, LayoutError, LayoutItem};
use telar_components::{ItemProps, SeparatorProps, SubmenuProps, item, separator, submenu};

/// A context menu's row as data: the editor's modes each add the rows that apply to what was asked about, and the catalogue's menu takes its rows as children only once it opens.
#[derive(Clone)]
pub enum MenuEntry {
    Row {
        label: String,
        hint: String,
        act: Rc<dyn Fn()>,
        enabled: bool,
    },
    Sub {
        label: String,
        entries: Vec<MenuEntry>,
    },
    /// `height` because every row of a menu stands one height, the tallest it holds.
    Custom {
        widget: Rc<dyn Fn() -> Result<Box<dyn LayoutItem>, LayoutError>>,
        act: Rc<dyn Fn()>,
        height: f32,
    },
    Separator,
}

impl MenuEntry {
    pub fn row(
        label: impl Into<String>,
        hint: impl Into<String>,
        act: impl Fn() + 'static,
    ) -> Self {
        MenuEntry::Row {
            label: label.into(),
            hint: hint.into(),
            act: Rc::new(act),
            enabled: true,
        }
    }

    pub fn disabled(self) -> Self {
        match self {
            MenuEntry::Row {
                label, hint, act, ..
            } => MenuEntry::Row {
                label,
                hint,
                act,
                enabled: false,
            },
            other => other,
        }
    }

    fn build(&self) -> Result<Box<dyn LayoutItem>, LayoutError> {
        match self {
            MenuEntry::Row {
                label,
                hint,
                act,
                enabled,
            } => {
                let props = ItemProps::props()
                    .label(label.clone())
                    .disabled(!enabled)
                    .on_press({
                        let act = Rc::clone(act);
                        move || act()
                    });
                let props = match hint.is_empty() {
                    true => props,
                    false => props.hint(hint.clone()),
                };
                item(props.build())
            }
            MenuEntry::Sub { label, entries } => submenu(
                SubmenuProps::props()
                    .label(label.clone())
                    .children(rows(entries.clone()))
                    .build(),
            ),
            MenuEntry::Custom { widget, act, .. } => {
                let (widget, act) = (Rc::clone(widget), Rc::clone(act));
                item(
                    ItemProps::props()
                        .on_press(move || act())
                        .children(Children::one(move || widget()))
                        .build(),
                )
            }
            MenuEntry::Separator => separator(SeparatorProps::props().build()),
        }
    }
}

pub fn rows(entries: Vec<MenuEntry>) -> Children {
    Children::new(move || entries.iter().map(MenuEntry::build).collect())
}

pub fn row_height(entries: &[MenuEntry], row: f32) -> f32 {
    entries.iter().fold(row, |tallest, entry| match entry {
        MenuEntry::Custom { height, .. } => tallest.max(*height),
        MenuEntry::Sub { entries, .. } => row_height(entries, tallest),
        _ => tallest,
    })
}
