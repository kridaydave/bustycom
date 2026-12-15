// kind = "pass"
// stdout = "14 1 42 24 4\n"
// exit = 0
//
// A compound assignment through a call index reads its place once, as rustc does.
// Desugaring it into a read and a write of the same place, which is what the
// operator means for a place a reader can write twice, would call `slot` twice.
// `slot` counts its calls, so the count is what separates one evaluation from two:
// rustc prints `4` for the four assignments, and a build that evaluated each index
// twice would print `8` while still showing plausible element values.
// ---
struct Masks {
    bits: [u16; 4],
}

fn slot(calls: &mut i32, at: u8) -> usize {
    *calls += 1;
    usize::from(at)
}

fn main() {
    let mut calls = 0;
    let mut m = Masks { bits: [7, 7, 7, 7] };
    let byte = 2u8;
    m.bits[slot(&mut calls, byte)] &= !1u16;
    m.bits[slot(&mut calls, byte)] |= 8;
    let mut v = [1i64, 2, 3];
    v[slot(&mut calls, 1)] += 40;
    v[slot(&mut calls, 2)] <<= 3;
    println!("{} {} {} {} {}", m.bits[2], v[0], v[1], v[2], calls);
}
