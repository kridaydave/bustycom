// kind = "pass"
// stdout = "4 999 6\n"
// exit = 0
//
// `(self.call)(haystack, self.label)` calls a value, not a name: the callee is a
// struct field holding a function pointer, and `(s.call)(…)` at the call site is
// the same shape. memchr's searcher dispatches this way, and a call whose callee
// is anything but a path had no lowering before this case.
// ---
struct Searcher {
    call: fn(&[u8], u8) -> Option<usize>,
    label: u8,
}

fn find(haystack: &[u8], needle: u8) -> Option<usize> {
    let mut at = 0;
    while at < haystack.len() {
        if haystack[at] == needle {
            return Some(at);
        }
        at += 1;
    }
    None
}

fn never(_haystack: &[u8], _needle: u8) -> Option<usize> {
    None
}

impl Searcher {
    fn run(&self, haystack: &[u8]) -> usize {
        match (self.call)(haystack, self.label) {
            Some(at) => at,
            None => 999,
        }
    }
}

fn main() {
    let hay = b"hello world";
    let s = Searcher { call: find, label: b'o' };
    let t = Searcher { call: never, label: b'o' };
    println!("{} {} {}", s.run(hay), t.run(hay), (s.call)(hay, b'w').unwrap_or(0));
}
