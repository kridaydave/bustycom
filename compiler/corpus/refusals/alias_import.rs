// An import of a type alias names a def the import path does not carry yet: a
// surface this build has not built (BUSTY002). A qualified path still names it.
mod m {
    pub type Pair<T> = (T, T);
}

use m::Pair;

fn main() {}
