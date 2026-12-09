// A pattern's scrutinee may be a reference — `match r { Some(v) => … }` where
// `r: &Option<T>` — because rustc's default binding mode reads the reference
// through before the variants are matched. `&mut Option<T>` likewise, and a
// `&self` method reads its own field's option the same way.

struct Holder {
    slot: Option<i64>,
}

impl Holder {
    fn peek(&self) -> i64 {
        match &self.slot {
            Some(v) => v + 1000,
            None => -1,
        }
    }
}

fn taken(r: &mut Option<i64>) -> i64 {
    match r {
        Some(v) => {
            println!("taken {}", v);
            0
        }
        None => 0,
    }
}

fn main() {
    let o: Option<i64> = Some(5);
    let r: &Option<i64> = &o;
    match r {
        Some(v) => println!("annotated {}", v),
        None => println!("annotated none"),
    }
    if let Some(v) = r {
        println!("iflet {}", v);
    }
    let h = Holder { slot: Some(2) };
    println!("{}", h.peek());
    let empty = Holder { slot: None };
    println!("{}", empty.peek());
    let mut m: Option<i64> = Some(7);
    println!("{}", taken(&mut m));
    let mut n: Option<i64> = Some(1);
    while let Some(v) = &mut n {
        println!("loop {}", v);
        n = None;
    }
    println!("done");
}
