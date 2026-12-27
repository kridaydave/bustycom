// kind = "pass"
// stdout = "true\n"
// exit = 0
// ---
fn main() {
    let res: Result<(), usize> = Ok(());
    let left = &res;
    let copied = *left;
    let ok = match copied {
        Ok(()) => true,
        Err(_) => false,
    };
    println!("{ok}");
}
