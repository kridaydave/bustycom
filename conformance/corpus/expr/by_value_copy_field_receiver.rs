// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// A by-value method receiver on a `Copy` field place. `index_iter(self)` takes
// `Effects` by value, and it is called as `self.0.index_iter()` where `self` is a
// `&Display` and `self.0` is a field — a place, not a local. rustc copies the field
// out because `Effects` is `Copy`; this build refused every by-value receiver on a
// non-local place to avoid the partial move a non-`Copy` field would be. Anstyle's
// `Effects::index_iter` is exactly this call (`effect.rs:325`), behind `clap`.
// ---
#[derive(Copy, Clone)]
struct Effects(u32);

impl Effects {
    fn index_iter(self) -> u32 {
        self.0
    }
}

struct Display(Effects);

impl Display {
    fn render(&self) -> u32 {
        self.0.index_iter()
    }
}

fn main() {
    let d = Display(Effects(7));
    println!("{}", d.render());
}
