// kind = "pass"
// stdout = "5 hello 5\n5 5\n"
// exit = 0
// ---
// A `-> &str` body that hands back a `&String`: `String`'s own `deref` is what
// rustc coerces through, and a `&str` here is the two words — the buffer and the
// length — that sit behind the one-word reference.
//
// This was a silent miscompile on master, and the same shape as the `-> &[T]` one
// the boxed-slice borrow unit fixed: `expect` keeps a container's borrow as the
// borrow so that a caller who wanted a view can build it, and a *return* has no
// caller. `fn view(s: &String) -> &str { s }` handed back the one-word reference
// where the two-word view was promised, so the length was read out of the word
// beside the pointer and printed 0. The row reads the view's length, the view's
// text, and the owner's own length, because a view that is right about its bytes
// and wrong about its length is what the defect printed.
//
// The call argument is here as the control: `take(&owned)` and `take(view(&owned))`
// both answer 5, so the fix reaches the return position without moving the
// argument position it shares its mechanism with. Valgrind on this case: five
// allocations, five frees, nothing in use at exit — the `String` is still its
// binding's to free after the view reads it.

fn view(s: &String) -> &str {
    s
}

fn take(s: &str) -> usize {
    s.len()
}

fn main() {
    let owned = String::from("hello");
    let seen = view(&owned);
    println!("{} {} {}", seen.len(), seen, owned.len());
    println!("{} {}", take(view(&owned)), take(&owned));
}
