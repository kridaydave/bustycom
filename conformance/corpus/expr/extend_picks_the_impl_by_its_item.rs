// kind = "pass"
// stdout = "[1, 2]\n[3]\n"
// exit = 0
//
// One generic trait implemented at **two argument lists** on one type, picked by
// what the call's argument iterates. `S` implements `Extend<u64>` and
// `Extend<String>`, and the receiver alone cannot tell them apart: rustc selects
// the impl whose argument list is the item the argument hands over.
//
// Two shapes, because they answer the question from two different places:
//
// * `push_all` takes `I: IntoIterator<Item = u64>` and passes it straight to
//   `extend`. The item is **declared** in the bound, so the parameter itself names
//   the impl — that is the shape `proc_macro2`'s `stream.extend(tokens)` writes and
//   this build refused until it read the binding.
// * `extend_by_map` passes `it.into_iter().map(..)`, whose item comes from the
//   adaptor rather than from a written bound.
//
// The `Extend<String>` arm pushes `99` per item, so a wrong pick could not print
// what rustc prints: the first row would read `[99, 99]`.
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

fn push_all<I: IntoIterator<Item = u64>>(s: &mut S, items: I) {
    s.extend(items);
}

fn extend_by_map<I: IntoIterator<Item = u64>>(s: &mut S, items: I) {
    s.extend(items.into_iter().map(|item| item + 0));
}

fn main() {
    let mut first = S { seen: Vec::new() };
    push_all(&mut first, vec![1u64, 2]);
    println!("{:?}", first.seen);

    let mut second = S { seen: Vec::new() };
    extend_by_map(&mut second, vec![3u64]);
    println!("{:?}", second.seen);
}
