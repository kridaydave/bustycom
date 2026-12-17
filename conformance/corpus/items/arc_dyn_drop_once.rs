// kind = "pass"
// stdout = "40 10\nfree dial 9\nfree gauge 4\n"
// exit = 0
//
// A shared-counted handle of a trait object is released exactly once, and the
// value inside its block is the one whose destructor runs: `Arc::new(Gauge)` in a
// position that declared `Arc<dyn Measure>` is the unsizing coercion, and the
// block it allocated at the concrete type is the block the handle releases.
//
// Three failures are visible in that stream:
//
//   - a release that never runs prints no drop line and leaks the block (valgrind
//     says 24 bytes definitely lost, which stdout alone cannot show);
//   - a release that runs twice prints a drop line twice, and frees a block the
//     allocator already has;
//   - a block whose count sits at the wrong offset never reaches zero, so neither
//     count nor destructor runs — the shape this case was written after, where the
//     counts were looked for at the object's own size instead of the value's.
//
// The two impls answer differently on purpose (`reading * 10` versus `degrees +
// 1`), so the printed pair also pins that each handle carries its own table.
// Verified under `valgrind --leak-check=full --error-exitcode=1`: exit 0.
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
    let a: std::sync::Arc<dyn Measure> = std::sync::Arc::new(Gauge { reading: 4 });
    let b: std::sync::Arc<dyn Measure> = std::sync::Arc::new(Dial { degrees: 9 });
    println!("{} {}", a.units(), b.units());
}
