// kind = "pass"
// stdout = "dropE 1\ndropE 2\ndropE 3\n"
// exit = 101
//
// An element's destructor that panics, running inside a release the vector itself
// started: `clear` releases `E(1)`, `E(2)` panics, and the release has to resume at
// `E(3)` rather than begin again. rustc prints each element once and ends with the
// panic's 101; the panic's own message is stderr and is not part of the bytes here.
//
// This is the shape that proves the release cursor. The first cut of the element
// glue advanced a loop variable of its own, so unwinding found the release's cursor
// still at 0 and gave `E(1)` and `E(2)` a second drop — `dropE 1`, `dropE 2` a
// second time, a `SIGABRT` from the allocator, and `E(3)` never released. The cursor
// is now a word of the frame that the unwind record points at, advanced *before* an
// element's glue runs, so a destructor that panics counts as having released its
// element. On master none of the three ran at all: `clear` released no elements.
// ---
struct E(u32);
impl Drop for E {
    fn drop(&mut self) {
        println!("dropE {}", self.0);
        if self.0 == 2 {
            panic!("destructor");
        }
    }
}
fn main() {
    let mut v: Vec<E> = Vec::new();
    v.push(E(1));
    v.push(E(2));
    v.push(E(3));
    v.clear();
    println!("after clear");
}
