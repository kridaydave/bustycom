// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// memchr's searcher in one file: an `unsafe fn(..)` pointer in a struct field,
// called through the field inside an `unsafe` block — `(self.call)(self, …)` in a
// `&self` method. The callee is a place, no move comes out of the borrow, and the
// call is indirect through a value rather than by name.
// ---
struct Searcher {
    call: unsafe fn(&Searcher, &[u8], u8) -> Option<usize>,
    label: u8,
}

unsafe fn find(s: &Searcher, haystack: &[u8], needle: u8) -> Option<usize> {
    let _ = s;
    let mut at = 0;
    while at < haystack.len() {
        if haystack[at] == needle {
            return Some(at);
        }
        at += 1;
    }
    None
}

impl Searcher {
    fn run(&self, haystack: &[u8]) -> usize {
        match unsafe { (self.call)(self, haystack, self.label) } {
            Some(at) => at,
            None => 999,
        }
    }
}

fn main() {
    let hay = b"hello world";
    let s = Searcher { call: find, label: b'o' };
    println!("{}", s.run(hay));
}
