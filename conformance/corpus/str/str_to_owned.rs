// kind = "pass"
// stdout = "AbC MiXeD true\ntrue\nkept=bbbbbbbbbbbbbbbbbbbb\n"
// exit = 0
//
// `ToOwned::to_owned` is in rustc's std prelude, so `"x".to_owned()` needs no
// import there and none here: the build answers it as the copy `to_string`
// already builds rather than as a second copy path. The owned answer outlives the
// buffer it was copied from and that buffer is then reused, so a `to_owned` that
// answered a view of its receiver would print the churn's text.
//
// `String::to_owned` and `String::to_string` are the same copy on a `String`
// (`ToOwned` answers `self.clone()`, and a `String`'s `ToString` is its
// `Display`), which is why both are here beside the `&str` receiver: they are one
// mechanism and a case that only exercised one of them would not see the other.
// ---
fn main() {
    let borrowed: String = "AbC".to_owned();
    let owned = String::from("MiXeD");
    let owned_again: String = owned.to_owned();
    println!("{} {} {}", borrowed, owned_again, borrowed == String::from("AbC"));
    println!("{}", owned.to_string() == owned_again);

    let kept: String = {
        let source = String::from("bbbbbbbbbbbbbbbbbbbb");
        source.to_owned()
    };
    let mut i = 0;
    while i < 30 {
        let stolen = String::from("dddddddddddddddddddddddddddddddd");
        let _ = stolen.len();
        i += 1;
    }
    println!("kept={}", kept);
}
