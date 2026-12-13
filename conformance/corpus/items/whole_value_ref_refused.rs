// kind = "refuse"
// code = "BUSTY002"
// stdout = "42\n"
// exit = 0
// ---
// The `ref y =>` form binds the whole matched value by reference, where a `ref`
// payload binding binds one field of it: the value in the scrutinee's place has
// no field to take the address of, and the shapes this build lowers a borrow
// through are the variant, struct and tuple ones beside this case. Refused by
// name, with the program rustc runs below it.

fn main() {
    let n = 42;
    match n {
        ref x => println!("{}", *x),
    }
}
