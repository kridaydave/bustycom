// kind = "refuse"
// stdout = "0 0\n"
// exit = 0
// code = "BUSTY002"
//
// A refusal rustc does NOT make — this is not proof of rustc's behaviour, it is a
// deliberate surface loss on our side. Two 1 MiB byte repeats cost rustc a 2 MiB
// stack frame and run; this build frames an array value at four times its bytes, so
// the same two arrays need 6,293,064 bytes, past the 5 MiB a default 8 MiB stack can
// hold with room for the caller chain. The backend refuses the function by name at
// lowering rather than emit a frame that dies on the guard page at run time, which is
// what an `i32` accumulator that wrapped used to produce (no `sub rsp` at all).
// ---
fn main() {
    let a = [0u8; 1048576];
    let b = [0u8; 1048576];
    println!("{} {}", a[0], b[0]);
}
