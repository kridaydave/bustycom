// kind = "error"
// code = "E0005"
//
// An or-pattern whose alternatives are literals inside `Some`: neither covers the
// option, so the `let` is refutable. Each alternative reads a payload the other
// did not bind, which is also the shape whose payload slots this build dropped
// while retargeting an alternative onto the first.
// ---
fn main() {
    let a: Option<u8> = Some(7);
    let (Some(1) | Some(2)) = a;
    println!("{:?}", a);
}
