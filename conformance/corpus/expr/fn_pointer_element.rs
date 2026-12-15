// kind = "pass"
// stdout = "12\n15\nnone\n2 2\n"
// exit = 0
//
// A function pointer is one word, so it is an array's, a vector's and an
// `Option`'s element exactly as a `*const T` is, and a call through one read out
// of a sequence is a call through a pointer value.
// ---
type Step = unsafe fn(&mut i32) -> i32;

fn add_two(n: &mut i32) -> i32 {
    *n += 2;
    *n
}

fn add_three(n: &mut i32) -> i32 {
    *n += 3;
    *n
}

fn main() {
    let table: [Step; 2] = [add_two, add_three];
    let mut n = 10;
    println!("{}", unsafe { (table[0])(&mut n) });
    let mut steps: Vec<Step> = Vec::new();
    steps.push(add_three);
    steps.push(add_two);
    println!("{}", unsafe { (steps[0])(&mut n) });
    let absent: Option<Step> = None;
    match absent {
        Some(step) => println!("{}", unsafe { step(&mut n) }),
        None => println!("none"),
    }
    println!("{} {}", steps.len(), table.len());
}
