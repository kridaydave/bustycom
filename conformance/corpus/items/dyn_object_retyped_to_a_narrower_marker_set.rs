// kind = "pass"
// stdout = "40\n40\n60\n"
// exit = 0
//
// An object restated as the same trait with a narrower promise: `Box<dyn Speak +
// Send>` into a `Box<dyn Speak>`, and a `&mut (dyn Speak + Send)` lent shared as a
// `&dyn Speak`. No table work is needed — an auto-trait marker has no entry — so
// the value is retyped and both words stay where they are.
//
// This is the direction that can regress into a wrong answer rather than a
// refusal: the coercion used to accept *any* object for any other, so a table
// that was never rebuilt answered the new trait's slots. Every call here reads the
// number its own table holds, so a build that retabled or dropped the second word
// prints something else.
// ---
trait Speak {
    fn id(&self) -> i64;
}

struct Echo {
    value: i64,
}

impl Speak for Echo {
    fn id(&self) -> i64 {
        self.value * 10
    }
}

fn through_box(value: &Box<dyn Speak>) -> i64 {
    value.id()
}

fn main() {
    let owned: Box<dyn Speak + Send> = Box::new(Echo { value: 4 });
    let plain: Box<dyn Speak> = owned;
    println!("{}", plain.id());
    println!("{}", through_box(&plain));
    let mut held: Box<dyn Speak + Send + Sync> = Box::new(Echo { value: 6 });
    let borrowed: &mut (dyn Speak + Send) = &mut *held;
    let shared: &dyn Speak = borrowed;
    println!("{}", shared.id());
}
