// kind = "pass"
// stdout = "wide\ntrue\nfalse\ntrue\nfalse\ntrue\ntrue\ntrue\nfalse\ntrue\nsixty-four true\n"
// exit = 0
// ---
// `cfg!` folds to a `bool` before the program runs, decided against the same table
// `#[cfg]` is decided against: the gated `word()` above and the predicate below
// cannot disagree about one build, and neither can disagree with rustc's.
#[cfg(target_pointer_width = "64")]
fn word() -> &'static str {
    "wide"
}

#[cfg(target_pointer_width = "32")]
fn word() -> &'static str {
    "narrow"
}

fn main() {
    println!("{}", word());
    println!("{}", cfg!(target_pointer_width = "64"));
    println!("{}", cfg!(target_pointer_width = "32"));
    println!("{}", cfg!(unix));
    println!("{}", cfg!(windows));
    println!("{}", cfg!(all(unix, target_arch = "x86_64")));
    println!("{}", cfg!(any(windows, unix)));
    println!("{}", cfg!(not(windows)));
    println!("{}", cfg!(target_os));
    println!("{}", cfg!(target_os = "linux"));
    let label = if cfg!(target_pointer_width = "64") { "sixty-four" } else { "other" };
    println!("{} {}", label, cfg!(debug_assertions));
}
