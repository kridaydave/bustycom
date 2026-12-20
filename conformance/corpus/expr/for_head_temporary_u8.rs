// kind = "pass"
// stdout = "0\n7\n"
// exit = 0
//
// The same head over `u8`, printed as two separate reads so the pair cannot hide a
// wrong element behind a right one: `0` and then `7`.
//
// Before the head's temporary was extended this printed `0` and then `4`, and
// `48`, `52`, `16` on other runs of the same binary. The element was freed heap, so
// nothing compared two runs and no lane could see it: the address is stable, the
// bytes at it are not. The stability is measured outside the corpus (forty runs, one
// value, valgrind clean); this row is the byte comparison that pins the right one.
// ---
fn main() {
    for (i, x) in vec![7u8].iter().enumerate() {
        println!("{}", i);
        println!("{}", x);
    }
}
