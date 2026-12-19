// kind = "pass"
// stdout = "5 3\n"
// exit = 0
//
// TLDR: `core::mem::take` writes the type's own `Default` back into the place, not
// zeros. The counter is five in the value taken out and three in the place it came
// from, so a build that filled the destination with zero bytes reads `5 0` here.
//
// rustc's `take` is `replace(dest, T::default())`, and this build's prelude called a
// zero-fill intrinsic instead — which is `Default` only for a number, a `bool`, a
// `char`, a `String` and a `Vec`, so the call was refused for every other type with a
// sentence recommending `mem::replace`. `clap_builder` takes a `Command`
// (`command.rs:4397`) and stopped there. Written as the `replace` rustc writes, the
// call is the `Default` impl the type declares, and a type that declares none is the
// `E0277` bound rustc reports for the same program.
// ---
struct Counter {
    n: u64,
}

impl Default for Counter {
    fn default() -> Counter {
        Counter { n: 3 }
    }
}

fn main() {
    let mut counter = Counter { n: 5 };
    let was = core::mem::take(&mut counter);
    println!("{} {}", was.n, counter.n);
}
