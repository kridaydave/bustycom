// kind = "pass"
// stdout = "7 9 0\n"
// exit = 0
// ---
// A repeat at the accepted side of the bound in the widest element this build
// lays out: `[0u64; 65535]` is 512 kB, the same 65,535 count as `repeat_boundary`
// and eight times the bytes. The count is what the array bound is written in, so
// the narrative that 65,536..1,048,576 crashes an LLVM assembler has to pass
// through a shape like this one — and no case wrote it.
fn main() {
    let mut a = [0u64; 65535];
    a[0] = 7;
    a[65534] = 9;
    println!("{} {} {}", a[0] + a[1], a[65534], a[32767]);
}
