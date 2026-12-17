// kind = "pass"
// stdout = "own drop 1\ncalled in module\n"
// exit = 0
//
// A crate's own `fn drop` is a module item, and a prelude name is the lowest
// priority binding there is: the crate's function wins where it is declared, and
// the prelude's still answers in a module that declares none. Both readings are in
// one program, so a build that let the prelude's `drop` shadow the crate's own
// function would release the argument here and print the crate's answer for
// neither call.
// ---
fn drop(value: u8) -> u8 {
    println!("own drop {}", value);
    value + 1
}

mod elsewhere {
    pub fn go() {
        let s = String::from("in module");
        drop(s);
        println!("called in module");
    }
}

fn main() {
    let n = drop(1);
    let _ = n;
    elsewhere::go();
}
