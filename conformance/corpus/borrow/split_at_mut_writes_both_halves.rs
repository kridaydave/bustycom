// kind = "pass"
// stdout = "9 8\n9 8\n9 8\n9 8\n"
// exit = 0
//
// `split_at_mut` — the one method of `[T]`'s `&mut self` family a `for`-loop-shaped
// build cannot stand in for, and which this build refused `E0599` on every receiver
// where rustc runs it.
//
// Four receivers, because they resolve by three different routes and each has its own
// wall: an array by the unsized coercion, a `Vec` and a field of a struct through the
// slice its deref names (the field one is the place a `&mut` view has to reach), and a
// `&mut Vec` binding, whose view is the receiver's second word. The writes are the
// assertion: the two halves are exclusive views of the *receiver's* buffer, so a pair
// built as a copy of the elements would print `1 2` here and still compile.
//
// The pair is also the one borrow shape the `E0499` rule beside it must permit: the
// two halves come out of one borrow and are disjoint by construction, so indexing both
// is a program, not a second mutable borrow of one place.
// ---
fn array() {
    let mut arr = [1u32, 2, 3, 4];
    let (a, b) = arr.split_at_mut(2);
    a[0] = 9;
    b[0] = 8;
    println!("{} {}", a[0], b[0]);
}

fn vector() {
    let mut v = vec![1u32, 2, 3, 4];
    let (a, b) = v.split_at_mut(2);
    a[0] = 9;
    b[0] = 8;
    println!("{} {}", v[0], v[2]);
}

struct Holder {
    items: Vec<u32>,
}

fn field() {
    let mut h = Holder { items: vec![1u32, 2, 3] };
    let (a, b) = h.items.split_at_mut(1);
    a[0] = 9;
    b[0] = 8;
    println!("{} {}", h.items[0], h.items[1]);
}

fn through_a_reference() {
    let mut v = vec![1u32, 2, 3, 4];
    let r = &mut v;
    let (a, b) = r.split_at_mut(2);
    a[0] = 9;
    b[0] = 8;
    println!("{} {}", a[0], b[0]);
}

fn main() {
    array();
    vector();
    field();
    through_a_reference();
}
