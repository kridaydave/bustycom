// Option carried through a function, mapped, defaulted, and taken apart.
fn first_char(s: &str) -> Option<char> {
    s.chars().next()
}

fn label(s: &str) -> Option<String> {
    let c = first_char(s)?;
    Some(c.to_string() + "-tail")
}

fn main() {
    println!("{:?} {:?}", first_char("hello"), first_char(""));
    let n: Option<i32> = Some(3);
    println!("{}", n.map(|x| x * 2).unwrap_or(0));
    println!("{}", n.unwrap_or(0));
    println!("{:?}", label("abc"));
    if let Some(v) = n {
        println!("some {}", v);
    }
}
