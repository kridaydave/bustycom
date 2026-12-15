// kind = "pass"
// stdout = "0 0\n"
// exit = 0
//
// Two 1 MiB arrays in one frame, which this backend refused until the copy of an
// array value stopped passing through a temporary. A repeat fills a temporary and
// the binding copies it; that copy used to materialise the whole array as a value,
// so the frame reserved a slot for it as well as for the binding, and two 1 MiB
// arrays framed 6,293,080 bytes — past the 5 MiB this backend will hold in a default
// 8 MiB stack once the caller chain has room. The copy is bytes now, so the same two
// arrays frame under the bound and the program runs, which is what rustc does with
// it. Three of them still refuse, at 6,293,280 bytes by name, and that is the bound
// doing its job rather than a wrap: the frame is counted in `i64` and refused before
// the prologue emits a byte.
// ---
fn main() {
    let a = [0u8; 1048576];
    let b = [0u8; 1048576];
    println!("{} {}", a[0], b[0]);
}
