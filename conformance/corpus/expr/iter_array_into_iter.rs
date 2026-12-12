// kind = "pass"
// stdout = "6 6\n"
// exit = 0
//
// `into_iter()` on an array by name and on the literal written in place. Both build a
// vector of the array's element and the loop owns it; an unsuffixed `[1, 2, 3]`
// settles on rustc's `i32` fallback at that vector, which is the whole point — the
// open element used to reach codegen as `Vec<{integer}>` and come back as a
// `BUSTY001` on a program rustc runs.
// ---
fn main() {
    let a = [1, 2, 3];
    let mut by_name = 0;
    for x in a.into_iter() {
        by_name += x;
    }
    let mut in_place = 0;
    for y in [1, 2, 3].into_iter() {
        in_place += y;
    }
    println!("{} {}", by_name, in_place);
}
