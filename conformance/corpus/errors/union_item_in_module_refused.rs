// kind = "refuse"
// code = "BUSTY002"
// stdout = ""
// exit = 0
//
// The same item one module down, and the same answer: a `union` inside `mod inner`
// is refused by name at its own span. The nesting must not decide whether a
// program gets a diagnostic — an item kind is a fact about the tree, and the walk
// that reads it visits a module's items exactly as it visits the crate's.
// ---
mod inner {
    pub union Bits {
        pub whole: u64,
    }

    pub fn make() -> Bits {
        Bits { whole: 7 }
    }
}

fn main() {
    let bits = inner::make();
    let _ = unsafe { bits.whole };
}
