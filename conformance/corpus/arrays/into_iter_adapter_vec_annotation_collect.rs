// kind = "pass"
// stdout = "2\ny\n2\n4 2\n2\n"
// exit = 0
//
// The correct spelling beside `errors/into_iter_map_vec_annotation.rs` and its
// `filter`/`rev`/`cloned` kin: the same chains with the `.collect()` rustc requires.
// They stay `pass` rows so the refusal those cases demand cannot widen into the
// programs rustc runs — a `Vec` from a chain is written with `collect`, and every
// adapter here still hands its item on exactly as before.
// ---
fn main() {
    let a = ["x".to_string(), "y".to_string()];
    let mapped: Vec<String> = a.iter().map(|s| s.clone()).collect();
    println!("{}", mapped.len());

    let filtered: Vec<&String> = a.iter().filter(|s| s.len() == 1).collect();
    println!("{}", filtered[1]);

    let reversed: Vec<&String> = a.iter().rev().collect();
    println!("{}", reversed.len());

    let numbers = [3i64, 1, 4, 1];
    let cloned: Vec<i64> = numbers.iter().cloned().rev().collect();
    println!("{} {}", cloned.len(), cloned[0] + cloned[2]);

    let owned: Vec<usize> = a.iter().map(|s| s.len()).collect();
    println!("{}", owned.len());
}
