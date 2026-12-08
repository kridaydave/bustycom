// An array of a type this build cannot copy has no element-wise clone either, so the
// derive refuses the field rather than writing an impl that does not compile.
#[derive(Clone)]
struct Two {
    value: u64,
}

#[derive(Clone)]
struct Pair {
    values: [Two; 2],
}

fn main() {
    let a = Pair { values: [Two { value: 1 }, Two { value: 2 }] };
    let b = a.clone();
    println!("{}", b.values[0].value);
}
