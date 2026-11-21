[logic]
use ::config::theme::FontRole;

/// One form row: its label in the left column, whatever control the caller puts in the slot on the right.
///
/// The label column is a fixed width so every row on a page lines up down the same edge — a form whose controls start at a different x on each row reads as a list of unrelated things.
pub struct Props {
    #[props(into)]
    pub label: Reactive<String> = Reactive::of(String::new),
    #[props(default)]
    pub children: Children,
}

let label = props.label;

[view]
row align:center gap:(crate::scale::space::md()) width:100%
    text "{label.get()}" width:120 shrink:0 color:$theme.subtle font_size:$theme.font(FontRole::Body)
    children props.children
