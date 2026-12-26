// kind = "pass"
// stdout = "err\n"
// exit = 0
// ---
//
// A type alias whose right-hand side is an application of a generic struct
// written from another module, used as the `map_err` closure's return type:
// `clap_builder`'s `type Error = error::Error<DefaultFormatter>` sits in
// `Result<String, Error>` as an open application. The instance's argument is
// what the finaliser has to materialise, or the MIR temporary keeps `Ty::App`
// and codegen refuses the body as an open type it has no layout for.
mod err {
    pub struct E<F = super::D> {
        pub f: F,
    }
    impl<F> E<F> {
        pub fn invalid(f: F) -> Self {
            E { f }
        }
    }
}

struct D;
type Err = err::E<D>;

fn produce() -> Result<String, i32> {
    Err(7)
}

fn main() {
    let mapped = produce().map_err(|_| Err::invalid(D));
    match mapped {
        Ok(v) => println!("ok {}", v),
        Err(e) => {
            let _ = e.f;
            println!("err");
        }
    }
}
