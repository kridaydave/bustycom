// kind = "refuse"
// code = "BUSTY002"
// stdout = "7\n"
// exit = 0
//
// Two wrappers deep: rustc walks as many `Deref` levels as the name needs, this
// build walks one. The method exists, so what is missing is the surface — an
// `E0599` here would name a method rustc finds.
// ---
struct M {
    v: i64,
}

impl M {
    fn get(&self) -> i64 {
        self.v
    }
}

struct W {
    m: M,
}

impl std::ops::Deref for W {
    type Target = M;

    fn deref(&self) -> &M {
        &self.m
    }
}

struct O {
    w: W,
}

impl std::ops::Deref for O {
    type Target = W;

    fn deref(&self) -> &W {
        &self.w
    }
}

fn main() {
    let o = O { w: W { m: M { v: 7 } } };
    println!("{}", o.get());
}
