// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
// `it.into_iter()` where `it` is a type with its own `impl Iterator`: rustc's
// blanket `impl<I: Iterator> IntoIterator for I` answers the value itself, and
// this build's bound side already applied that rule — a written
// `I: IntoIterator` holds of a type that is `Iterator` — while the call side
// found no impl row to resolve.
//
// proc-macro2's `Debug for IntoIter` hands an iterator to `DebugList::entries`,
// whose body asks `iterable.into_iter()` of its `I`; one caller's answer was an
// `E0599` for a method rustc has. The type has no `IntoIterator` of its own here,
// which is the point: only the blanket rule can answer it.
struct Counter(u32);

impl Iterator for Counter {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.0 == 0 {
            return None;
        }
        self.0 -= 1;
        Some(self.0)
    }
}

fn main() {
    let counter = Counter(3);
    let mut total = 0;
    for value in counter.into_iter() {
        total += value;
    }
    println!("{}", total);
}
