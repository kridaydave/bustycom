// kind = "pass"
// stdout = "2 5\n"
// exit = 0
// ---
//
// memchr's `One::find` in one file, which is where this was found: an `unsafe fn`
// method called through `self` inside a closure that is an argument of another
// function, with the whole call written inside one `unsafe` block.
//
// rustc's `unsafe` block is a scope, and the closure is written inside that scope,
// so the closure's body is in the same unsafe context — the call needs no block of
// its own. Reading the closure as a body of its own and asking it for `unsafe`
// refused this program (`E0133`) where rustc compiles it, which is what memchr's
// `SearcherKind::find` hit.
struct One {
    needle: u8,
}

fn search<F: Fn(usize, usize) -> Option<usize>>(haystack: &[u8], f: F) -> Option<usize> {
    f(0, haystack.len())
}

impl One {
    unsafe fn find_raw(&self, haystack: &[u8], start: usize, end: usize) -> Option<usize> {
        let mut at = start;
        while at < end {
            if haystack[at] == self.needle {
                return Some(at);
            }
            at += 1;
        }
        None
    }

    fn find(&self, haystack: &[u8]) -> Option<usize> {
        unsafe { search(haystack, |s, e| self.find_raw(haystack, s, e)) }
    }
}

fn main() {
    let one = One { needle: b'n' };
    let haystack = b"banana";
    match one.find(haystack) {
        Some(at) => println!("{} {}", at, haystack.len() - 1),
        None => println!("none"),
    }
}
