// kind = "refuse"
// stdout = "3\n"
// exit = 0
// code = "BUSTY002"
// phrase = "`extern \"system\"` block"
// ---
// A refusal rustc does not make: `extern "system"` is the C convention on this
// target, so rustc builds this program and prints `3`. This build emits one
// calling convention for another object's symbol — `extern "C"` — and says so by
// name rather than lowering a `system` block as if the two were the same on every
// target it might be asked for.
unsafe extern "system" {
    fn abs(i: i32) -> i32;
}

fn main() {
    println!("{}", unsafe { abs(-3) });
}
