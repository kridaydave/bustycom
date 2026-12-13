// kind = "pass"
// stdout = "3 7 [2, 3, 4]\n3\n99\n2 1\n3 2\n5 104\nempty\n[3, 4] 2 5\n"
// exit = 0
// ---
// `memchr`'s `enum Imp<'a> { Borrowed(&'a [u8]) }`: a slice field is the two
// words a `&str` field already is, and this row pins the length word surviving a
// store into a struct, an enum and an array of structs, a write through a
// `&mut [u8]` field, and a subslice read back out of one.
struct Cow<'a> {
    bytes: &'a [u8],
    tag: u8,
}

struct Sink<'a> {
    out: &'a mut [u8],
}

enum Imp<'a> {
    Borrowed(&'a [u8]),
    Empty,
}

fn main() {
    let data = [1u8, 2, 3, 4, 5];
    let c = Cow { bytes: &data[1..4], tag: 7 };
    println!("{} {} {:?}", c.bytes.len(), c.tag, c.bytes);

    let mut buf = [10u8, 20, 30];
    {
        let mut w = Sink { out: &mut buf[..] };
        let n = w.out.len();
        w.out[2] = 99;
        println!("{}", n);
    }
    println!("{}", buf[2]);

    let rows = [Cow { bytes: b"aa", tag: 1 }, Cow { bytes: b"bbb", tag: 2 }];
    let mut total = 0;
    for row in &rows {
        println!("{} {}", row.bytes.len(), row.tag);
        total = total + row.bytes.len() as u64;
    }

    let i = Imp::Borrowed(b"hello");
    match i {
        Imp::Borrowed(s) => println!("{} {}", s.len(), s[0]),
        Imp::Empty => println!("empty"),
    }
    let e = Imp::Empty;
    match e {
        Imp::Borrowed(s) => println!("{}", s.len()),
        Imp::Empty => println!("empty"),
    }
    let sub = &c.bytes[1..];
    println!("{:?} {} {}", sub, sub.len(), total);
}
