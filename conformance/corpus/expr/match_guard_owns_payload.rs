// kind = "pass"
// stdout = "abc!\nabcdef\nnone\n"
// exit = 0
// ---
// A guard on an arm that binds an owning payload, with a second arm binding the
// same payload. The first arm's `s` is a value the arm owns, and a guard that
// answers false must leave the scrutinee whole for the arm below it to bind
// again: clearing the scrutinee before the guard ran would hand the second arm an
// empty option, and dropping the first binding on the way out would free a buffer
// the second arm still reads. `len()` is read through the binding, so the guard
// runs after the pattern bound it — never folded into the pattern.
fn tag(option: Option<String>) -> String {
    match option {
        Some(s) if s.len() == 3 => {
            let mut owned = s;
            owned.push('!');
            owned
        }
        Some(s) => s,
        None => String::from("none"),
    }
}

fn main() {
    println!("{}", tag(Some(String::from("abc"))));
    println!("{}", tag(Some(String::from("abcdef"))));
    println!("{}", tag(None));
}
