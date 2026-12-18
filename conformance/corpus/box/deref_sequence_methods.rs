// kind = "pass"
// stdout = "6 Some(1) 15 15\n"
// exit = 0
//
// A sequence behind a box answers its own methods: `Box<Vec<T>>` and
// `Box<[T; N]>` reach the vector and the array through the box, and
// `Box<[T]>` is the pair of words itself. rustc's autoderef stops on the
// unsized sequence each time, and `iter`/`first` are `[T]`'s, so the walk
// reads the pointee where it lies — the box's level is the dereference and
// nothing is copied out of it.
// ---
fn main() {
    let words = Box::new(vec![1u8, 2, 3]);
    let mut total = 0u8;
    for b in words.iter() {
        total += *b;
    }
    let first = words.first();
    let bytes: Box<[u8]> = Box::from([7u8, 8]);
    let mut byte_total = 0u8;
    for b in bytes.iter() {
        byte_total += *b;
    }
    let array = Box::new([4u8, 5, 6]);
    let mut array_total = 0u8;
    for b in array.iter() {
        array_total += *b;
    }
    println!("{} {:?} {} {}", total, first, byte_total, array_total);
}
