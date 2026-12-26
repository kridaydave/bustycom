// kind = "pass"
// stdout = "5\n"
// exit = 0
// ---
//
// `unwrap_or_else` on `Option<&u8>` (the niche `OptRef` row), as clap_builder's
// `get_count` uses on `get_one::<u8>()`: the closure answers the reference the
// absent payload would have been.
fn get() -> Option<&'static u8> {
    Some(&5)
}

fn main() {
    let x = get().unwrap_or_else(|| panic!("none"));
    println!("{}", x);
}
