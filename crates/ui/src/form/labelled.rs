use telar::{LayoutItem, Reactive};

use crate::descriptor::Built;
use crate::form::field_row::{FieldRowProps, field_row};
use crate::layout::built_once;

/// `control` in a form row under `label`, for a control built before its row.
pub fn labelled(label: Reactive<String>, control: Box<dyn LayoutItem>) -> Built {
    field_row(
        FieldRowProps::props()
            .label(label)
            .children(built_once(control))
            .build(),
    )
}
