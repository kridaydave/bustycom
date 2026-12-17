// kind = "pass"
// stdout = "len 3\nguard ran\nguard ran\nguard ran\nthree ended\nfirst len 3\nsecond len 2\ntagged ran\ntagged ran\nguard ran\nguard ran\nguard ran\nboth ended\nempty len 0\nempty ended\nbefore drop\nguard ran\nguard ran\nafter drop\ndone\n"
// exit = 0
//
// An array of zero-sized guards: `[Guard; 3]` releases three values through a loop
// whose element address is the array's own, because an element of a zero-sized
// element type has no stride to step over. The element glue was the same
// unemitted symbol the field case hit; the loop itself already knew what to do with
// a `void` element.
//
// `[Guard; 0]` is the control — an empty array releases nothing — and the explicit
// `std::mem::drop(pair)` covers the second release site rather than scope end.
// ---
struct Guard;

impl Drop for Guard {
    fn drop(&mut self) {
        println!("guard ran");
    }
}

struct Tagged;

impl Drop for Tagged {
    fn drop(&mut self) {
        println!("tagged ran");
    }
}

fn main() {
    {
        let three = [Guard, Guard, Guard];
        println!("len {}", three.len());
    }
    println!("three ended");
    {
        let mixed = [Guard, Guard, Guard];
        println!("first len {}", mixed.len());
        let second = [Tagged, Tagged];
        println!("second len {}", second.len());
    }
    println!("both ended");
    {
        let empty: [Guard; 0] = [];
        println!("empty len {}", empty.len());
    }
    println!("empty ended");
    {
        let pair = [Guard, Guard];
        println!("before drop");
        std::mem::drop(pair);
        println!("after drop");
    }
    println!("done");
}
