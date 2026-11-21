telar::rsx_modules!();

pub fn telar_all_previews() -> Vec<telar::preview::Preview> {
    [telar_rsx_previews(), preview::previews()].concat()
}
