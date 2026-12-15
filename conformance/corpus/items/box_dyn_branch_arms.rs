// kind = "pass"
// stdout = "40 10\n40 10 1007\n40 10\n10\n1007\n"
// exit = 0
//
// A branch is a coercion site for the object it is asked to become, and each arm
// builds its own table: `if n == 0 { Box::new(Gauge ..) } else { Box::new(Dial ..) }`
// answering `-> Box<dyn Measure>` is Gauge's table on one path and Dial's on the
// other. The two impls answer differently on purpose (`reading * 10` versus
// `degrees + 1`), so a build that unified the arms with one another — `expected
// `Box<Gauge>`, found `Box<Dial>`` — refused the program, and one that settled a
// single table for the row prints `40 40` on the first line.
//
// Four spellings of the same position, because each reaches the join by its own
// path: a function body's tail, a `match` with three concrete arms, a `&dyn`
// return whose arms are two different borrows, and an `if` written directly as a
// call argument. The last two lines are the argument and the `let` annotation.
// ---
trait Measure {
    fn units(&self) -> i64;
}

struct Gauge {
    reading: i64,
}

struct Dial {
    degrees: i64,
}

struct Band {
    span: i64,
}

impl Measure for Gauge {
    fn units(&self) -> i64 {
        self.reading * 10
    }
}

impl Measure for Dial {
    fn units(&self) -> i64 {
        self.degrees + 1
    }
}

impl Measure for Band {
    fn units(&self) -> i64 {
        self.span + 1000
    }
}

fn boxed(n: i64) -> Box<dyn Measure> {
    if n == 0 {
        Box::new(Gauge { reading: 4 })
    } else {
        Box::new(Dial { degrees: 9 })
    }
}

fn matched(n: i64) -> Box<dyn Measure> {
    match n {
        0 => Box::new(Gauge { reading: 4 }),
        1 => Box::new(Dial { degrees: 9 }),
        _ => Box::new(Band { span: 7 }),
    }
}

fn borrow<'a>(flag: bool, gauge: &'a Gauge, dial: &'a Dial) -> &'a dyn Measure {
    if flag {
        gauge
    } else {
        dial
    }
}

fn units_of(measure: Box<dyn Measure>) -> i64 {
    measure.units()
}

fn main() {
    println!("{} {}", boxed(0).units(), boxed(1).units());
    println!("{} {} {}", matched(0).units(), matched(1).units(), matched(2).units());
    let gauge = Gauge { reading: 4 };
    let dial = Dial { degrees: 9 };
    println!("{} {}", borrow(true, &gauge, &dial).units(), borrow(false, &gauge, &dial).units());
    let flag = 1 > 0;
    let held: Box<dyn Measure> = if flag {
        Box::new(Dial { degrees: 9 })
    } else {
        Box::new(Gauge { reading: 4 })
    };
    println!("{}", held.units());
    println!("{}", units_of(if flag { Box::new(Band { span: 7 }) } else { Box::new(Gauge { reading: 4 }) }));
}
