// kind = "pass"
// stdout = "inclusive low\nexclusive in\nexclusive edge in\nopen in\nopen6 out\nupper in\nupper exclusive out\n255 in\n0 in\ntwo levels low\ntwo levels hi other\nchar gl\nnegative in\nnegative exclusive in\nmutable other\nkeyword in\n"
// exit = 0
//
// ---
// A range pattern against a reference compares what the reference names. rustc's
// default binding mode reads the reference through, so `match r { b'0'..=b'7' }`
// over an `&u8` is one scalar comparison and never a pointer comparison, and
// `&&u8` is the same question one layer further out.
//
// This build answered `BUSTY002: a range pattern against a &u8` from proc-macro2
// 1.0.107's `src/fallback.rs:1103` — the `Some(b'0'..=b'7')` arm of a `match` on
// cargo's own argv — and it was never a missing name: `check_match` peels the
// scrutinee's own reference layers, and a range written *inside* a variant, a
// struct field or a tuple element meets the layer that `pattern_peel` now reads
// through one at a time, in `TPat::RefDeref` — the same node a written `&pat`
// lowers to, so the test is a dereference and not a copy.
//
// Every form is here because they have separate tests in the lowering: inclusive
// at both ends, exclusive at the top, open from a value (`b'5'..`), open to one
// (`..=b'5'`, `..b'5'`), and both ends at the type's own extremes (255 and 0 for a
// `u8`), where an absent bound is the last value the type has and the range is
// inclusive there whatever `..` was written. The `char` and signed arms are the
// same comparison over the two other scalar shapes a range may name, and the
// `&mut u8` arm is the mode a `ref mut` binding takes.
fn main() {
    let v: u8 = b'5';
    let r: &u8 = &v;
    match r {
        b'0'..=b'7' => println!("inclusive low"),
        b'8'..=b'9' => println!("inclusive high"),
        _ => println!("inclusive other"),
    }
    match r {
        b'0'..b'6' => println!("exclusive in"),
        _ => println!("exclusive out"),
    }
    match r {
        b'5'..b'6' => println!("exclusive edge in"),
        _ => println!("exclusive edge out"),
    }
    match r {
        b'5'.. => println!("open in"),
        _ => println!("open out"),
    }
    match r {
        b'6'.. => println!("open6 in"),
        _ => println!("open6 out"),
    }
    match r {
        ..=b'5' => println!("upper in"),
        _ => println!("upper out"),
    }
    match r {
        ..b'5' => println!("upper exclusive in"),
        _ => println!("upper exclusive out"),
    }
    let top: u8 = 255;
    let tr: &u8 = &top;
    match tr {
        b'0'.. => println!("255 in"),
        _ => println!("255 out"),
    }
    let zero: u8 = 0;
    let zr: &u8 = &zero;
    match zr {
        ..=0 => println!("0 in"),
        _ => println!("0 out"),
    }
    let rr = &r;
    match rr {
        b'0'..=b'7' => println!("two levels low"),
        _ => println!("two levels other"),
    }
    let hi: u8 = b'9';
    let hr: &u8 = &hi;
    let hrr = &hr;
    match hrr {
        b'0'..=b'7' => println!("two levels hi low"),
        _ => println!("two levels hi other"),
    }
    let c: char = 'k';
    let rc: &char = &c;
    match rc {
        'a'..='f' => println!("char af"),
        'g'..='l' => println!("char gl"),
        _ => println!("char other"),
    }
    let n: i32 = -4;
    let rn: &i32 = &n;
    match rn {
        -9..=-1 => println!("negative in"),
        _ => println!("negative out"),
    }
    match rn {
        -9..0 => println!("negative exclusive in"),
        _ => println!("negative exclusive out"),
    }
    let mut m: u8 = 7;
    let mr: &mut u8 = &mut m;
    match mr {
        b'0'..=b'7' => println!("mutable in"),
        _ => println!("mutable other"),
    }
    let w: u8 = b'x';
    match &w {
        b'a'..=b'z' => println!("keyword in"),
        b'0'..=b'9' => println!("digit in"),
        _ => println!("neither"),
    }
}
