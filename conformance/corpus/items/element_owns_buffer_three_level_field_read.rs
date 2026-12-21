// kind = "pass"
// stdout = "deep\n"
// exit = 0
// ---
// Three fields below the index, one more struct than
// `items/element_owns_buffer_deep_field_read`. It is here because a guard or a
// lowering that answers two levels is still a depth-N bug one level further down:
// the place walk is a walk, and this is the shape that says so.

struct In {
    name: String,
}

struct Mid {
    i: In,
}

struct Out {
    m: Mid,
}

fn main() {
    let v: Vec<Out> = vec![Out { m: Mid { i: In { name: String::from("deep") } } }];
    println!("{}", v[0].m.i.name);
}
