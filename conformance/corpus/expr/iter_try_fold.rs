// kind = "pass"
// stdout = "6 0 7\n"
// exit = 0
//
// ---
// `try_fold` with an `Option<B>` try type: the walk stops at the first `None`
// and answers `None`, an empty sequence answers `Some(init)`, and each `Some`
// step replaces the accumulator. The first chain is `serde_json`'s
// `Value::pointer` shape: a reference accumulator against a materialised
// adapter chain over `String` tokens.
fn main() {
    let parts = vec!["a".to_string(), "~1b".to_string(), "c".to_string()];
    let lengths = parts
        .iter()
        .skip(1)
        .map(|x| x.replace("~1", "/"))
        .try_fold(parts.len(), |acc, token| Some(acc + token.len()));
    let stopped = parts
        .iter()
        .try_fold(0usize, |acc, token| if token.len() > 1 { None } else { Some(acc + 1) });
    let empty: Vec<String> = Vec::new();
    let start = empty.iter().try_fold(7usize, |acc, token| Some(acc + token.len()));
    println!("{} {} {}", lengths.unwrap(), match stopped { Some(v) => v, None => 0 }, start.unwrap());
}
