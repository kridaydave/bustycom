// kind = "pass"
// stdout = "drop 1\n"
// exit = 101
//
// The frame owns a vector when the division panics, so unwinding releases it: the
// element's glue, then the buffer, exactly once. The release cursor a frame's
// unwind walks from starts at zero on a path that never reached the release, which
// is what keeps the walk from freeing the elements from an index nobody wrote.
// ---
struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn main() {
    let rows = vec![Noisy { id: 1 }];
    let mut i = 0;
    while i < 1 {
        let b = i;
        println!("{}", 1 / b);
        i = i + 1;
    }
}
