// kind = "pass"
// stdout = "holder 7\nguard ran\nholder ended\nouter made\nguard ran\nouter ended\npair made\nguard ran\ntagged ran\npair ended\nchain made\nguard ran\ntagged ran\nchain ended\nguard ran\nreplaced\nguard ran\nreplace ended\ndone\n"
// exit = 0
//
// A zero-sized destructor inside something else. Two sites skipped these: the layout
// walk of a glue refused a zero-sized aggregate before it reached the fields, so a
// zero-sized type with a zero-sized `Drop` field ran neither destructor; and
// `collect_adts_into` never recorded a zero-sized type at all, so the glue function
// the body *called* was never emitted — `BUSTY002 names a symbol it never declares`,
// an error rather than silence, on `Holder { g: Guard, n: 7 }`.
//
// Every field of a zero-sized value sits at the value's own address, so the field
// walk hands the same pointer to each in declaration order, after the value's own
// `drop` — which is the order rustc runs `Chain { outer: Outer { g: Guard }, tag:
// Tagged }` in: the chain's fields in declaration order, each recursively. The
// replacement block drops the value it displaces before storing the new one.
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

struct Holder {
    g: Guard,
    n: u8,
}

struct Outer {
    g: Guard,
}

struct Pair(Guard, Tagged);

struct Chain {
    outer: Outer,
    tag: Tagged,
}

fn main() {
    {
        let h = Holder { g: Guard, n: 7 };
        println!("holder {}", h.n);
    }
    println!("holder ended");
    {
        let o = Outer { g: Guard };
        println!("outer made");
    }
    println!("outer ended");
    {
        let p = Pair(Guard, Tagged);
        println!("pair made");
    }
    println!("pair ended");
    {
        let c = Chain { outer: Outer { g: Guard }, tag: Tagged };
        println!("chain made");
    }
    println!("chain ended");
    {
        let mut h = Holder { g: Guard, n: 1 };
        h.g = Guard;
        println!("replaced");
    }
    println!("replace ended");
    println!("done");
}
