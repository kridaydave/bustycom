// kind = "pass"
// stdout = "6 4\n"
// exit = 0
//
// A by-value method receiver on a *field place*: `self.1.index_iter()` where
// `index_iter(self)` takes the iterator by value. The field is `Copy`, so rustc
// reads a copy out of the borrow that holds it — anstyle's `effect.rs:325` is
// `self.0.index_iter()`, one error that stood between `anstyle` and
// `clap`/`clap_builder`.
// ---
#[derive(Clone, Copy)]
struct IndexIter {
    next: u32,
}

impl IndexIter {
    fn index_iter(self) -> u32 {
        self.next
    }
}

struct Style(u8, IndexIter);

impl Style {
    fn indices(&self) -> u32 {
        self.1.index_iter()
    }
}

fn main() {
    let style = Style(4, IndexIter { next: 6 });
    println!("{} {}", style.indices(), style.0);
}
