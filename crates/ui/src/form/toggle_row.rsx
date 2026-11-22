[logic]
use crate::form::field_row::{field_row, FieldRowProps};
use crate::form::recorder::record_field;

/// A labeled switch bound to `value`. The switch itself is the catalog's, so it looks like every other one in the shell.
pub struct Props {
    #[props(into)]
    pub label: Reactive<String> = Reactive::of(String::new),
    pub value: RwSignal<bool> = signal(false),
}

let value = props.value;
record_field(&value);
let label = props.label;
let name = label.clone();

[view]
field_row label:label
    toggle checked:value color:$theme.accent a11y_label:"{name.get()}"
