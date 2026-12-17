// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// The correct spelling beside `errors/into_iter_array_vec_annotation.rs`: the same
// array and the same `Vec<String>` annotation, with the `.collect()` rustc requires.
// It stays a `pass` row so the refusal the case beside it demands cannot widen into
// the program rustc runs.
// ---
fn main() {
    let a = ["x".to_string(), "y".to_string()];
    let v: Vec<String> = a.into_iter().collect();
    println!("{}", v.len());
}
