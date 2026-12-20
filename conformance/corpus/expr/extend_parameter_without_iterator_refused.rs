// kind = "error"
// code = "E0277"
// rustc_codes = ["E0277"]
//
// The neighbour of `extend_picks_the_impl_by_its_item`, and the other half of the
// same question: an argument that names **no** iterator at all. `Extend::extend`
// requires `I: IntoIterator` and `bad` writes no such bound, so rustc refuses the
// declaration with `E0277` — "`I` is not an iterator" is what it says, and the
// bound is what it means.
//
// This is the shape that made the pick above dangerous: with the argument's item
// deciding the impl, an argument that declares nothing has no item to decide with,
// and the call is refused rather than guessed. The build compiled this program
// before the bound was recorded, which is the wrong acceptance the pick would
// otherwise have introduced.
// ---
struct S {
    seen: Vec<u64>,
}

impl core::iter::Extend<u64> for S {
    fn extend<I: IntoIterator<Item = u64>>(&mut self, items: I) {
        for item in items {
            self.seen.push(item);
        }
    }
}

impl core::iter::Extend<String> for S {
    fn extend<I: IntoIterator<Item = String>>(&mut self, items: I) {
        for _item in items {
            self.seen.push(99);
        }
    }
}

fn bad<I>(s: &mut S, items: I) {
    s.extend(items);
}

fn main() {
    let mut s = S { seen: Vec::new() };
    bad(&mut s, vec![1u64]);
    println!("{}", s.seen.len());
}
