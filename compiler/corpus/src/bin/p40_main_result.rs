//! `fn main() -> Result<(), E>`: rustc's `Termination for Result<T, E>` in the
//! one arm this build has. The body is typed against the declared `Result`, so
//! `?` and `return Err(..)` lower exactly as they do in any function, and the
//! `Ok(())` it ends on is the process's status 0. The sibling
//! `p41_main_result_err` takes the `Err` arm, which prints `Error: {err:?}` on
//! stderr and exits 1.
fn step(n: i64) -> Result<i64, String> {
    if n < 0 {
        return Err("negative".to_string());
    }
    Ok(n * 2)
}

fn main() -> Result<(), String> {
    let a = step(4)?;
    let b = step(0)?;
    println!("{} {}", a, b);
    Ok(())
}
