// kind = "pass"
// stdout = "1000\n"
// exit = 0
// ---
// A `Box<Z>` is never allocated, so its release frees nothing: a thousand of them
// made and dropped in a loop must neither free an address that was never a block
// nor keep one alive. The count is the program's own; the obligation the corpus
// cannot see is the free, which is checked under valgrind.
struct Marker;

fn main() {
    let mut made = 0u32;
    for _ in 0..1000 {
        let boxed = Box::new(Marker);
        let inner: &Marker = &*boxed;
        let _ = std::mem::size_of_val(inner);
        made += 1;
    }
    println!("{}", made);
}
