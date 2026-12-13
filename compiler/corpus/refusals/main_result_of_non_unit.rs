// `main`'s `Result` may only carry `()`: rustc's `Termination for Result<T, E>`
// needs `T: Termination`, and this build has `()` in that position and nothing
// else, so `Ok(1)` is rustc's E0277 rather than a program whose `main` would have
// to print a status nobody wrote.
fn main() -> Result<i64, String> {
    Ok(1)
}
