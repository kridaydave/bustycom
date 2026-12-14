// kind = "pass"
// stdout = "40 10\nfree dial 9\nfree gauge 4\n"
// exit = 0
//
// A `Box<dyn Measure>` frees its object through the table's slot 0, and exactly
// once: the concrete destructor is chosen per value, not per trait. Each concrete
// type prints on drop, and the expected stdout carries one line per object, in
// reverse binding order (`b` then `a`, as rustc drops locals). Three failures are
// visible in that stream:
//
//   - a double free prints a drop line twice;
//   - a missing free prints neither line;
//   - a table that named the wrong type's destructor prints the wrong value
//     (`free dial 4` or `free gauge 9`).
//
// So this row is sensitive to each half of the exactly-once rule. Verified under
// valgrind's full leak check against the build that passes it: no errors and no
// bytes definitely lost. The destructors run in `Drop`, which is the one place a
// boxed object's release can be observed from the program's own stdout.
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

impl Drop for Gauge {
    fn drop(&mut self) {
        println!("free gauge {}", self.reading);
    }
}

impl Drop for Dial {
    fn drop(&mut self) {
        println!("free dial {}", self.degrees);
    }
}

fn main() {
    let a: Box<dyn Measure> = Box::new(Gauge { reading: 4 });
    let b: Box<dyn Measure> = Box::new(Dial { degrees: 9 });
    println!("{} {}", a.units(), b.units());
}
