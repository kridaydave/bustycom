// `vec![]` whose element a later use names — clap_builder's
// `let mut args = vec![];` in `unroll_args_in_group`
// (`src/builder/command.rs:5056`), where the loop below pushes `Id`s into it.
//
// rustc gives the empty literal a body-scoped element variable and settles it from
// the first use that names one; a statement-at-a-statement checker has nothing to
// take it from and refuses the program. The shapes here are the ones a caller
// writes: a suffixed `push`, an unsuffixed `push` that falls back after the body is
// walked, a `&mut Vec<u8>` argument, a `String` element (whose buffer the vector
// owns) read back out, a struct element behind a field, and a borrow annotated at
// the binding. Every one prints what rustc prints.

struct Id {
    name: u8,
}

fn takes(v: &mut Vec<u8>) -> usize {
    v.push(7);
    v.len()
}

fn main() {
    let mut v = vec![];
    v.push(1u8);
    v.push(2u8);
    println!("{:?}", v);

    let mut w = vec![];
    let n = takes(&mut w);
    println!("{} {:?}", n, w);

    let mut z = vec![];
    z.push(3);
    println!("{:?}", z);

    let mut s = vec![];
    s.push(String::from("abc"));
    println!("{}", s[0].len());

    let mut ids = vec![];
    ids.push(Id { name: 9 });
    println!("{}", ids[0].name);

    let mut t = vec![];
    t.push(4u8);
    let r: &Vec<u8> = &t;
    println!("{} {}", r.len(), t.len());
}
