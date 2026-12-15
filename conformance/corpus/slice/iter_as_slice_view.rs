// kind = "pass"
// stdout = "3 10 2 20 0\n11 3 3\n"
// exit = 0
//
// `as_slice` is the read a stepped walk is asked for — the rest of the sequence
// from where the cursor sits, copied nowhere. Both sequence walks are pinned:
// `slice::Iter` before the first step (the whole sequence), after one (all but
// that one, and the element now at the front of the view) and spent (empty),
// which is the read syn's `Punctuated` makes of a walk it has stepped; and
// `vec::IntoIter`, whose view is the buffer it owns.
// ---
extern crate alloc;

fn rest(it: &core::slice::Iter<u32>) -> usize {
    it.as_slice().len()
}

fn main() {
    let v = vec![10u32, 20, 30];
    let mut it: core::slice::Iter<u32> = v.iter();
    let whole = rest(&it);
    let first = *it.next().unwrap();
    let left = rest(&it);
    let front = it.as_slice()[0];
    while it.next().is_some() {
    }
    let spent = rest(&it);
    println!("{} {} {} {} {}", whole, first, left, front, spent);

    let w = vec![11u32, 7, 2];
    let own: alloc::vec::IntoIter<u32> = w.into_iter();
    let head = own.as_slice()[0];
    let len = own.as_slice().len();
    println!("{} {} {}", head, len, own.len());
}
