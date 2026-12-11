// kind = "pass"
// stdout = "7\n40\n"
// exit = 0
//
// see compiler/corpus/src/bin/tup_ref_field.rs for the same program
// ---
fn first(p: &(u64, u64)) -> u64 { p.0 }
fn second(p: &(u64, u64)) -> u64 { p.1 }
fn via_index(v: &[(u64, u64)], i: usize) -> u64 { v[i].1 }
pub fn main() {
    let owned = (3u64, 4u64);
    let pair: &(u64, u64) = &owned;
    println!("{}", first(pair) + second(pair));
    let table = [(10u64, 20u64), (30u64, 40u64)];
    println!("{}", via_index(&table, 1));
}
