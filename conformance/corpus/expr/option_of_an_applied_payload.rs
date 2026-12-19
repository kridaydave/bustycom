// kind = "pass"
// stdout = "Some(\"ab\") Some(5) 0 Some(2) 8\n5\n"
// exit = 0
//
// `csv 1.4.0`'s `ByteRecord::get`, reduced to its mechanism: a getter answers an
// `Option` whose payload is a **crate's own generic, applied** — `Ring<usize>`, the
// shape `csv`'s `Bounds::get` answers as `Option<Range<usize>>` — and the caller
// projects through it with `map`. The literal is an open application (`Ring<?>`)
// while its arguments are being inferred, and an element is a shape the store names
// by `DefId`, so the application has to become the instantiation before the payload
// can be held; asked before that, the answer was "this build has no `Option` of that
// payload" for a payload it can lay out perfectly well.
//
// Every line is a distinct question, so a payload that loses its instantiation on
// the way out prints a different number rather than the same one: the projected
// range indexes the buffer (a `Range` payload handed on as two `usize`s would slice
// nothing), the unchanged payload keeps its field values, and the `Option<&T>`
// receiver's answer is a new value rather than a copy of the borrowed one.
// ---
struct Ring<T> {
    start: T,
    end: T,
}

struct Bounds {
    ends: Vec<usize>,
}

impl Bounds {
    fn get(&self, i: usize) -> Option<Ring<usize>> {
        if i >= self.ends.len() {
            return None;
        }
        Some(Ring {
            start: if i == 0 { 0 } else { self.ends[i - 1] },
            end: self.ends[i],
        })
    }
}

fn main() {
    let text: &[u8] = b"abcde";
    let b = Bounds {
        ends: vec![2, 5],
    };

    let first: Option<Ring<usize>> = b.get(0);
    let slice = first.map(|r| std::str::from_utf8(&text[r.start..r.end]).unwrap());
    let second = b.get(1).map(|r| r.end);
    let missing = b.get(2).map(|r| r.start).unwrap_or(0);

    let kept = b.get(1).map(|r| r);
    let started = kept.map(|r| r.start);

    let grown = b
        .get(0)
        .and_then(|r| Some(Ring { start: r.end, end: r.end + 3 }));

    let whole = Ring {
        start: 1usize,
        end: 4usize,
    };
    let borrowed: Option<&Ring<usize>> = Some(&whole);
    let shifted = borrowed.map(|r| Ring {
        start: r.start + 4,
        end: r.end + 4,
    });

    println!(
        "{:?} {:?} {} {:?} {}",
        slice,
        second,
        missing,
        started,
        shifted.map(|r| r.end).unwrap_or(0)
    );
    println!("{}", grown.map(|r| r.end).unwrap_or(0));
}
