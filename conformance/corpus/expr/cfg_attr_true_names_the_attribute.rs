// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// The same attribute behind a predicate that holds: `all()` holds on every target, so
// `allow(unused)` really is written on the `let` — and it is inert there, because a
// lint level decides how loudly a diagnostic is reported and nothing about what runs.
// rustc builds and runs this program and this build prints what it prints.
//
// The resolution is the half being pinned: a build that refused the `cfg_attr` itself
// would refuse a program rustc accepts, and a build that dropped the whole statement
// instead of the attribute fails on the missing `y` rather than passing quietly.
//
// The case keeps the path it was written under when it was a refusal: a case named in
// master's scoreboard is removed by a decision recorded on master, never by a branch,
// so promoting it to `pass` is the edit a branch may make. The attribute that is *not*
// inert still refuses by the name the predicate produced —
// `cfg_attr_writes_a_repr_on_a_statement_refused.rs` is that direction.
// ---
fn main() {
    #[cfg_attr(all(), allow(unused))]
    let y = 1;
    println!("{}", y);
}
