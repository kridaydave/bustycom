// `==` and `!=` between two options whose payload is a crate struct —
// clap_builder's `self.num_vals == Some(ValueRange::EMPTY)`
// (`src/builder/arg.rs:4580`), where `ValueRange` derives `PartialEq` and `Eq`
// and nothing else. An equality asks the payload's `PartialEq` alone; the
// ordering half of `<` only exists where the operator asks for it, and an
// ordering between two options of a type with no `PartialOrd` is rustc's E0369
// against the *option*, not a claim about the payload.
#[derive(Copy, Clone, PartialEq, Eq)]
struct Range {
    start: usize,
    end: usize,
}

fn same(left: Option<Range>, right: Option<Range>) -> bool {
    left == right
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Ordered {
    first: u64,
    second: u64,
}

fn main() {
    // An equality over a `PartialEq`-only payload, on both arms.
    let empty = Some(Range { start: 0, end: 0 });
    let single = Some(Range { start: 1, end: 1 });
    println!("{} {} {}", same(empty, empty), same(empty, single), empty != single);
    println!("{} {}", same(None, None), same(empty, None));

    // The derived `PartialOrd` is rustc's field-by-field lexicographic walk: the
    // first field decides when it differs, the second decides only when the first
    // is equal, and two equal values are below neither.
    let base = Ordered { first: 2, second: 5 };
    println!("{} {}", base < Ordered { first: 3, second: 0 }, Ordered { first: 3, second: 0 } < base);
    println!("{} {}", base < Ordered { first: 2, second: 9 }, Ordered { first: 2, second: 4 } < base);
    println!("{} {}", base < Ordered { first: 2, second: 5 }, base == Ordered { first: 2, second: 5 });

    // And the same walk behind an option, which is `Option`'s own `Ord`.
    println!("{}", Some(base) < Some(Ordered { first: 2, second: 6 }));
}
