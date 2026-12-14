// kind = "pass"
// stdout = ""
// exit = 0
//
// The same item one module down: a `union` inside `mod inner`, constructed there
// and read from `main`. The nesting must not decide what a program means — an item
// kind is a fact about the tree, and the walk that reads it visits a module's items
// exactly as it visits the crate's. This began as a refusal case for the module
// walk that dropped the item silently; the item is registered now, and the row
// fails a build that drops it again at either depth: the name would not resolve
// and nothing would print.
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
