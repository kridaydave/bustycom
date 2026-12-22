// A path call writes its receiver the way the method declares it — `&os` for
// `&self`, the value for `self` — and a `&mut` written where `&self` is declared is
// rustc's one argument coercion. Every shape here is accepted on both compilers,
// so a rule that read the receiver out of a path call by borrowing it in the
// other direction (refusing these instead of the ones rustc refuses) diverges.
struct Counter {
    n: i64,
}

impl Counter {
    fn get(&self) -> i64 {
        self.n
    }
}

fn main() {
    let os = std::ffi::OsString::from("hi");
    let a = std::ffi::OsString::as_os_str(&os).len();
    let b = os.as_os_str().len();
    let owned = std::ffi::OsString::from("bye");
    let c = std::ffi::OsString::into_string(owned).unwrap();
    let mut counter = Counter { n: 7 };
    let d = Counter::get(&counter);
    let e = Counter::get(&mut counter);
    let new = String::new;
    let as_str: fn(&String) -> &str = String::as_str;
    let s = String::from("text");
    println!("{} {} {} {} {} {} {}", a, b, c, d, e, new().len(), as_str(&s).len());
}
