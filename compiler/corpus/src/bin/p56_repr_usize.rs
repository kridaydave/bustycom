// `#[repr(usize)]` on a fieldless enum asks for a discriminant as wide as a
// machine word — the tag this build already writes — so it is accepted and said
// out loud, and the enum is read the way rustc reads it: a variant through a
// `match`, which is the read a fieldless enum takes here.
#[repr(usize)]
enum Level {
    Error,
    Warn,
    Info,
    Debug,
}

#[repr(usize)]
enum Filter {
    Off,
    On,
}

fn name(level: Level) -> i64 {
    match level {
        Level::Error => 10,
        Level::Warn => 20,
        Level::Info => 30,
        Level::Debug => 40,
    }
}

fn label(filter: Filter) -> &'static str {
    match filter {
        Filter::Off => "off",
        Filter::On => "on",
    }
}

fn main() {
    println!("{} {}", name(Level::Warn), name(Level::Debug));
    println!("{}", label(Filter::On));
    println!("{}", name(Level::Error));
}
