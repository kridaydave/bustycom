// kind = "error"
// code = "BUSTY006"
// rustc_code = "none"
//
// `#[default]` names the empty *value*, so a variant that carries fields has no
// value to name: rustc refuses the mark — "the `#[default]` attribute may only be
// used on unit enum variants" — and reports it with no code at all, so this build
// carries `BUSTY006` for the sentence. A tuple field in the marked position is the
// shape that makes the rule visible; the field itself is `u8`, which every other
// position here accepts.
// ---
#[derive(Default)]
enum Level {
    #[default]
    Low(u8),
    High,
}

fn main() {
    let _ = Level::default();
}
