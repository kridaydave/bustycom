// kind = "pass"
// stdout = "3\n4\n"
// exit = 0
//
// A by-value receiver reached through a `&` copies the referent out when it is
// `Copy` — a load, not a move — where a referent that is not `Copy` is rustc's
// E0507. The refusal for the non-`Copy` one is `errors/move_out_of_ref_receiver`.
// ---
#[derive(Copy, Clone)]
struct Ansi256Color(pub u8);

impl Ansi256Color {
    pub const fn index(self) -> u8 { self.0 }
    fn render(&self) -> u8 { self.index() }
    fn bumped(&self) -> Ansi256Color { Ansi256Color(self.index() + 1) }
}

fn through(s: &Ansi256Color) -> u8 { s.index() }

fn main() {
    println!("{}", Ansi256Color(3).render());
    println!("{}", through(&Ansi256Color(3).bumped()));
}
