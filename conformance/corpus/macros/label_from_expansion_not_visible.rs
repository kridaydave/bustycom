// kind = "error"
// code = "E0426"
//
// A loop label a transcriber writes is the *expansion's* name, not the call
// site's: rustc's mixed-site hygiene gives `'outer` in `'outer: loop { … }` the
// definition's context, so the `break 'outer` the caller wrote names no loop it
// can see. This build carries no context — it renames the names a transcriber
// binds — so the label is renamed with the expansion and the caller's jump names
// nothing, which is rustc's own E0426. It used to resolve by name alone and
// compile the program, printing `after` for a jump rustc refuses.
// ---
macro_rules! wrap {
    ($($body:tt)*) => {
        'outer: loop {
            $($body)*
        }
    };
}

fn main() {
    wrap! {
        break 'outer;
    }
    println!("after");
}
