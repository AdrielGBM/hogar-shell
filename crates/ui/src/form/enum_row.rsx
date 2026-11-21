[logic]
use crate::form::field_row::{field_row, FieldRowProps};
use crate::form::recorder::{option_index, pick_option};

/// A labelled dropdown over a fixed set of options, bound to the one `value` holds, spelled as the file writes it.
pub struct Props {
    #[props(into)]
    pub label: Reactive<String> = Reactive::of(String::new),
    pub value: RwSignal<String> = signal(String::new()),
    #[props(into)]
    pub options: std::rc::Rc<[&'static str]> = std::rc::Rc::from(Vec::new()),
}

let options = props.options;
let value = props.value;
let picked = option_index(value.clone(), options.clone(), Some);
let label = props.label;

[view]
field_row label:label
    select selected:picked color:$theme.accent width:(::telar::SizeDimension::Auto) grow:1 basis:0 min_width:0 on_select:(move |at| pick_option(&value, &options, at))
        for opt in options.iter()
            item label:opt.to_string()
