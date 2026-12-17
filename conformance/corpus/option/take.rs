// kind = "pass"
// stdout = "Some(\"held\") None\nNone None\nSome('x') None true\nSome(\"abc\") None\nSome([1, 2, 3]) None\nSome(\"in a field\") None\nSome(\"through a reference\") None\n"
// exit = 0
//
// `Option::take` is rustc's `self.replace(None)` read in place: the payload moves
// to the caller and the place is left holding `None`. The second `take` of the
// same slot is the `None` side of the same arms, which is why it prints `None`
// twice rather than a stale payload.
//
// The payloads are here because the *two* representations of an `Option` write
// `None` differently: `Option<String>`, `Option<Vec<u8>>` and a struct field are
// the tagged `{ i1, T }` pair, whose `None` is all-zero bytes, while
// `Option<char>` and `Option<&str>` keep their tag in a niche — `0x11_0000` and a
// null data word. A `take` that zero-filled the slot would answer `Some('\0')`
// and `Some("")` for those two, so this fixture is a wrong answer waiting to
// happen rather than a second copy of the tagged case.
//
// The last two lines are the shapes the call is *for*: a `take` on a struct's
// field, and one behind `&mut Option<T>` in a function that drains a slot it does
// not own.
// ---
struct Holder {
    slot: Option<String>,
}

fn drain(slot: &mut Option<String>) -> Option<String> {
    slot.take()
}

fn main() {
    let mut held: Option<String> = Some(String::from("held"));
    let taken = held.take();
    println!("{:?} {:?}", taken, held);
    println!("{:?} {:?}", held.take(), held);

    let mut letter: Option<char> = Some('x');
    println!("{:?} {:?} {}", letter.take(), letter, letter.is_none());

    let text = String::from("abc");
    let mut view: Option<&str> = Some(text.as_str());
    println!("{:?} {:?}", view.take(), view);

    let mut nested: Option<Vec<u8>> = Some(vec![1, 2, 3]);
    println!("{:?} {:?}", nested.take(), nested);

    let mut holder = Holder { slot: Some(String::from("in a field")) };
    println!("{:?} {:?}", holder.slot.take(), holder.slot);

    let mut own = Some(String::from("through a reference"));
    println!("{:?} {:?}", drain(&mut own), own);
}
