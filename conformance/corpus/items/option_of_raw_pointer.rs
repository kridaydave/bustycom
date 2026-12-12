// kind = "pass"
// stdout = "2\nnone\n"
// exit = 0
//
// `Option<*const T>` is one tag beside one word — the shape `Option<&T>` already
// is — so one payload answers both spellings. `memchr` asks for it in a callback's
// signature (`impl FnMut(*const u8, *const u8) -> Option<*const u8>`) and that
// refusal was the whole of what stopped the crate there.
// ---
fn byte_at(hay: &[u8], at: usize) -> Option<*const u8> {
    let mut i = 0;
    while i < hay.len() {
        if i == at {
            return Some(hay.as_ptr().wrapping_add(i));
        }
        i += 1;
    }
    None
}

fn main() {
    let hay = [7u8, 2, 9];
    match byte_at(&hay, 1) {
        Some(p) => println!("{}", unsafe { *p } as u32),
        None => println!("none"),
    }
    match byte_at(&hay, 7) {
        Some(_) => println!("some"),
        None => println!("none"),
    }
}
