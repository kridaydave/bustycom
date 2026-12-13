// kind = "pass"
// stdout = "7\n"
// exit = 0
// ---
//
// The neighbouring read that must keep working: the same index expression on a vector
// whose element the signature names, so there is no binder to settle and the read is a
// plain one. A rule that refused every index read through a reference would pass the two
// rows beside this one and fail here.
fn take(v: &Vec<u8>) -> u8 {
    v[0]
}

fn main() {
    let v = vec![7u8, 8u8];
    println!("{}", take(&v));
}
