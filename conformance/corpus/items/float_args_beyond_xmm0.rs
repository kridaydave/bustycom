// kind = "pass"
// stdout = "123\n1\n2\n3\n4\n123\n3\n123\n"
// exit = 0
//
// A floating-point argument beyond the first reaches its own register: constants in
// the second and third position, mixed with a variable in the first, print what rustc
// prints, in `f64` and in `f32`.
//
// Two bugs lived here. The first is the one that reached a compiled program as a
// segfault: it read the constant into `xmm0` and then "renamed" it into `xmm<index>`
// with a hand-built opcode whose byte arithmetic overflows (`0xF8` plus eight per
// index overruns a byte at `xmm1`), so a debug build panicked in the compiler and a
// release build wrote whatever that encoding happened to say. The second survived the
// first fix: the temporary a constant is materialised into was written through `xmm0`,
// which by then held the argument in `xmm0`, so the first argument took the last
// constant's value — 5 where rustc says 4. Constants now wait in their slots until
// every register is ready, and each argument is read from the slot that owns it.
// ---
fn mix(a: f64, b: f64, c: f64) -> f64 { a * 100.0 + b * 10.0 + c }
fn first(a: f64, b: f64, c: f64) -> f64 { a }
fn second(a: f64, b: f64, c: f64) -> f64 { b }
fn third(a: f64, b: f64, c: f64) -> f64 { c }
fn addf(a: f64, b: f64) -> f64 { a + b }
fn mix32(a: f32, b: f32, c: f32) -> f32 { a * 100.0f32 + b * 10.0f32 + c }
fn main() {
    println!("{}", mix(1.0f64, 2.0f64, 3.0f64));
    println!("{}", first(1.0f64, 2.0f64, 3.0f64));
    println!("{}", second(1.0f64, 2.0f64, 3.0f64));
    println!("{}", third(1.0f64, 2.0f64, 3.0f64));
    println!("{}", addf(1.5f64, 2.5f64));
    println!("{}", mix32(1.0f32, 2.0f32, 3.0f32));
    let x: f64 = 1.0;
    println!("{}", addf(x, 2.0f64));
    println!("{}", mix(x, 2.0f64, 3.0f64));
}
