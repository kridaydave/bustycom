//! Boxes and drop glue: `Box::new` of a struct, a field read through the box, a
//! method borrowed through it, a value moved out of it, and a type whose `Drop`
//! runs at the end of the scope that owns it — in order, and once.

struct Meter {
    ticks: i64,
}

impl Meter {
    fn doubled(&self) -> i64 {
        self.ticks * 2
    }
}

struct Noisy {
    id: i64,
}

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.id);
    }
}

fn consume(noisy: Box<Noisy>) -> i64 {
    let n = noisy.id;
    n
}

fn pick(take: bool) -> i64 {
    let first = Noisy { id: 1 };
    if take {
        return first.id + 10;
    }
    let second = Noisy { id: 2 };
    second.id
}

fn main() {
    let mut meter = Box::new(Meter { ticks: 2 });
    println!("{}", meter.doubled());
    meter.ticks = 5;
    println!("{}", meter.doubled());
    let copy = *meter;
    println!("{}", copy.ticks);

    println!("{}", consume(Box::new(Noisy { id: 7 })));

    println!("{}", pick(false));
    println!("{}", pick(true));
}
