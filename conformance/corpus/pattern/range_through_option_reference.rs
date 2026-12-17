// kind = "pass"
// stdout = "payload low\npayload hi high\nnone none\npayload open in\npayload upper in\npayload upper exclusive in\ntwo levels low\nborrowed option low\nborrowed hi high\nborrowed open in\ntwo layers option low\nchar gl\niflet borrow low\niflet payload low\niflet borrowed option low\nelse low\nfield low\nfield hi high\npair first low\n"
// exit = 0
//
// ---
// The same range, one container in: the reference a `Some` payload is, the
// reference a payload is bound through, and the reference a struct field or a
// tuple element is met through all arrive at the checker as a scrutinee type that
// is itself a reference, and rustc's default binding mode reads each of them
// through.
//
// Four shapes, because the checker reaches them by four roads. `Some(..)` over an
// `Option<&u8>` has the payload's own reference; over an `Option<&&u8>` it has two
// layers, peeled one per turn; `match &opt { Some(..) }` has the option behind a
// borrow, so the payload local holds the payload's *address* and the test reads
// through it — which is where this build compared the pointer and took the
// wildcard arm instead (`match &o { Some(7) => .. }` over an `Option<i32>` printed
// the wrong line before this landing, with no diagnostic at all); and a field of a
// `match &hit { Hit { n: .. } }` is met by MIR at the field's own place, so the
// pattern is typed against the field and copies the value rather than the borrow.
//
// The `if let` and `let … else` arms are the same question at a different entry
// point in the checker, and the last three are the structural parents a scalar
// range is nested inside: a struct field, a tuple element, and a two-element
// tuple where only the first element is tested.
fn main() {
    let a: u8 = b'4';
    let b: u8 = b'9';
    let oa: Option<&u8> = Some(&a);
    let ob: Option<&u8> = Some(&b);
    let on: Option<&u8> = None;
    match oa {
        Some(b'0'..=b'7') => println!("payload low"),
        Some(_) => println!("payload some"),
        None => println!("payload none"),
    }
    match ob {
        Some(b'0'..=b'7') => println!("payload hi low"),
        Some(b'8'..=b'9') => println!("payload hi high"),
        _ => println!("payload hi other"),
    }
    match on {
        Some(b'0'..=b'7') => println!("none low"),
        Some(_) => println!("none some"),
        None => println!("none none"),
    }
    match oa {
        Some(b'0'..) => println!("payload open in"),
        _ => println!("payload open out"),
    }
    match oa {
        Some(..=b'4') => println!("payload upper in"),
        _ => println!("payload upper out"),
    }
    match oa {
        Some(..b'5') => println!("payload upper exclusive in"),
        _ => println!("payload upper exclusive out"),
    }
    // Two reference layers under a payload, spelled without a `&&` type: the
    // `Some` payload of `&Option<&u8>` is a reference to a reference.
    match &oa {
        Some(b'0'..=b'7') => println!("two levels low"),
        Some(_) => println!("two levels some"),
        None => println!("two levels none"),
    }
    let owned: Option<u8> = Some(b'5');
    match &owned {
        Some(b'0'..=b'7') => println!("borrowed option low"),
        Some(_) => println!("borrowed option some"),
        None => println!("borrowed option none"),
    }
    let owned_hi: Option<u8> = Some(b'9');
    match &owned_hi {
        Some(b'0'..=b'7') => println!("borrowed hi low"),
        Some(b'8'..=b'9') => println!("borrowed hi high"),
        _ => println!("borrowed hi other"),
    }
    match &owned {
        Some(b'5'..) => println!("borrowed open in"),
        _ => println!("borrowed open out"),
    }
    let rrowed = &owned;
    let rrowned = &rrowed;
    match rrowned {
        Some(b'0'..=b'7') => println!("two layers option low"),
        _ => println!("two layers option other"),
    }
    let c: char = 'k';
    let oc: Option<&char> = Some(&c);
    match oc {
        Some('a'..='f') => println!("char af"),
        Some('g'..='l') => println!("char gl"),
        _ => println!("char other"),
    }
    if let b'0'..=b'7' = &a {
        println!("iflet borrow low");
    } else {
        println!("iflet borrow other");
    }
    if let Some(b'0'..=b'7') = oa {
        println!("iflet payload low");
    } else {
        println!("iflet payload other");
    }
    if let Some(b'0'..=b'7') = &owned {
        println!("iflet borrowed option low");
    } else {
        println!("iflet borrowed option other");
    }
    let b'0'..=b'7' = &a else {
        println!("else other");
        return;
    };
    println!("else low");
    struct Hit {
        n: u8,
    }
    let hit = Hit { n: b'4' };
    match &hit {
        Hit { n: b'0'..=b'7' } => println!("field low"),
        Hit { n: b'8'..=b'9' } => println!("field high"),
        _ => println!("field other"),
    }
    let hit_hi = Hit { n: b'9' };
    match &hit_hi {
        Hit { n: b'0'..=b'7' } => println!("field hi low"),
        Hit { n: b'8'..=b'9' } => println!("field hi high"),
        _ => println!("field hi other"),
    }
    let pair = (b'2', b'9');
    match &pair {
        (b'0'..=b'7', b'0'..=b'7') => println!("pair both low"),
        (b'0'..=b'7', _) => println!("pair first low"),
        _ => println!("pair other"),
    }
}
