// kind = "pass"
// stdout = "6 9 30\n"
// exit = 0
//
// An `unsafe` block is lexical and reaches inside a closure written inside it, so
// the closures here need no second block: one calls an `unsafe fn` method on a
// captured `&self`, the other a free `unsafe fn` over a captured pointer. rustc
// compiles both; the sibling case `closure_over_unsafe_call_needs_block.rs` is the
// same program with the block taken away and must be `E0133`.
//
// The method is the half that was refused (the closure's body was checked with no
// unsafe context at all), and the free function is the half that compiled with no
// check anywhere. Both call sites are behind one `unsafe` block, which is the
// licence rustc asks for.
// ---
struct One {
    s: u8,
}

impl One {
    unsafe fn find_raw(&self, start: *const u8, end: *const u8) -> usize {
        (end as usize) - (start as usize) + self.s as usize
    }
}

unsafe fn distance(start: *const u8, end: *const u8) -> usize {
    (end as usize) - (start as usize)
}

fn search(hay: &[u8], f: impl Fn(*const u8, *const u8) -> usize) -> usize {
    f(hay.as_ptr(), unsafe { hay.as_ptr().add(hay.len()) })
}

fn via_method(one: &One, hay: &[u8]) -> usize {
    unsafe { search(hay, |s, e| one.find_raw(s, e)) }
}

fn via_free(hay: &[u8]) -> usize {
    unsafe { search(hay, |s, e| distance(s, e) * 3) }
}

fn main() {
    let hay = [1u8, 2, 3];
    let one = One { s: 3 };
    println!("{} {} {}", via_method(&one, &hay), via_free(&hay), via_method(&one, &hay) * 5);
}
