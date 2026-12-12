// kind = "pass"
// stdout = "2 1 0 \n4 3 2 1 \nn 3 2 1 \n"
// exit = 0
//
// A reversed range bound to a name rather than written at a `for` head. The value
// form materialises the range into a vector and reverses it, and an unsuffixed
// range's integer is open until something settles it — rustc defaults it to `i32`,
// and this build does the same here rather than letting an open `Vec<{integer}>`
// reach codegen as an internal error on a program rustc runs.
// ---
fn main() {
    let r = (0..3).rev();
    for v in r {
        print!("{} ", v);
    }
    println!("");

    let typed = (1i64..5).rev();
    for v in typed {
        print!("{} ", v);
    }
    println!("");

    let a = 1i64;
    let b = 4i64;
    let locals = (a..b).rev();
    print!("n ");
    for v in locals {
        print!("{} ", v);
    }
    println!("");
}
