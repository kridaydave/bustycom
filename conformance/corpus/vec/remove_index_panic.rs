// kind = "pass"
// stdout = "len 1\n"
// exit = 101
//
// `remove` at the length is out of bounds — the last removable index is the length
// minus one — and the panic comes from `busty_panic_index` with the live length
// beside the index asked for. Its own file, because the symbol is what the case
// tests and a neighbouring index operation would supply it.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    println!("len {}", v.len());
    let x = v.remove(1);
    println!("unreachable {}", x);
}
