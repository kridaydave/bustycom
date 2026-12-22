// kind = "pass"
// stdout = "outer 1 2 3 inner 20\n"
// exit = 0
//
// An array captured by `move` and read element by element after the closure was
// built printed `outer 0 0 0` where rustc prints `outer 1 2 3`.
//
// An array is the aggregate whose copy is a block move rather than a scalar load,
// so it is the case a take that zeroed the place leaves entirely at zero while the
// closure still holds the elements it read (`inner 20` is right on both sides).
// ---
fn main() {
    let arr = [1u64, 2, 3];
    let f = move || arr[1] * 10;
    println!("outer {} {} {} inner {}", arr[0], arr[1], arr[2], f());
}
