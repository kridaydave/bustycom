// kind = "pass"
// stdout = "true\ntrue\n7\n"
// exit = 0
//
// `None::<T>` at the payload it names is the empty option, and it is still a value
// where nothing expects one: the first line names its type, the second lets the
// binding stand alone, and the third shows a `Some` of the same payload arriving
// where a `None` was written — so a build that read the turbofish as decoration
// would have to fail the last line to print these three.
// ---
fn main() {
    let typed: Option<u8> = None::<u8>;
    println!("{}", typed.is_none());
    let bare = None::<i64>;
    println!("{}", bare.is_none());
    let answered: Option<i64> = Some(7);
    println!("{}", answered.unwrap_or(0));
}
