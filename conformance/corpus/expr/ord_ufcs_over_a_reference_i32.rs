// kind = "pass"
// stdout = "Less Equal\n"
// exit = 0
//
// `Ord::cmp(&1i32, &2i32)`: the ordering traits share the comparison mechanism, and
// this build already answered the qualified `cmp` for a number — the row is here so
// the equality's fix cannot silently take it away, and so the three traits the
// mechanism covers are pinned together.
// ---
fn main() {
    println!("{:?} {:?}", Ord::cmp(&1i32, &2i32), Ord::cmp(&2i32, &2i32));
}
