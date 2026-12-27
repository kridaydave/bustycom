// kind = "pass"
// stdout = "[\"b\", \"a\"]\n"
// exit = 0
//
// `Vec::splice` with an iterator whose `Into` conversion target is only named
// by the receiver's element type.
// ---
fn insert<I, T>(v: &mut Vec<String>, it: I)
where
    I: IntoIterator<Item = T>,
    T: Into<String>,
{
    v.splice(0..0, it.into_iter().map(Into::into));
}

fn main() {
    let mut v = vec![String::from("a")];
    insert(&mut v, vec![String::from("b")]);
    println!("{:?}", v);
}
