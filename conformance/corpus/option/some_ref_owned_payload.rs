// kind = "pass"
// stdout = "7 7\nhey 3 3\n8\n"
// exit = 0
//
// TLDR: `Some(ref v)` over an option the scrutinee owns borrows the payload's own
// slot, so the field is still whole afterwards and the arm may read it too.
//
// A written `ref` asks the same question a written `ref mut` does — does the
// scrutinee have a place a borrow may name — and the payload of an `Option` in a
// field is such a place. The first block reads the borrow and the field in one
// arm, which is the shape a copy would refuse with `E0382 use of moved value`;
// the second is the same borrow on a payload that owns its buffer, and the field
// still holds its three words afterwards.
//
// A `Some` payload of a *temporary* (`match make() { Some(ref v) => … }`) still
// refuses by name: this build releases the temporary where the statement ends, so
// a borrow that outlived it would name freed storage.
// ---
struct Held {
    opt: Option<i32>,
    text: Option<String>,
}

fn main() {
    let h = Held { opt: Some(7), text: Some(String::from("hey")) };
    match h.opt {
        Some(ref v) => println!("{} {}", *v, h.opt.unwrap_or(0)),
        None => println!("none"),
    }
    match h.text {
        Some(ref t) => println!("{} {} {}", t, t.len(), h.text.as_ref().unwrap().len()),
        None => println!("none"),
    }
    if let Some(ref v) = h.opt {
        println!("{}", *v + 1);
    }
}
