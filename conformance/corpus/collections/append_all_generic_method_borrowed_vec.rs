// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A generic trait method walks its `I: IntoIterator` parameter through a
// private generic nested function (`quote`'s `TokenStreamExt::append_all`
// shape), instantiated at `&Vec<T>`: the inferred argument must settle to the
// borrowed vector before the call is instantiated, and the nested function's
// `IntoIterator::IntoIter` projection must normalize to the borrowed element
// walk rather than staying an open generic.
// ---
struct Sink {
    total: u64,
}

trait Item {
    fn emit(&self, sink: &mut Sink);
}

trait Append {
    fn append_all<I>(&mut self, iter: I)
    where
        I: IntoIterator,
        I::Item: Item;
}

impl Append for Sink {
    fn append_all<I>(&mut self, iter: I)
    where
        I: IntoIterator,
        I::Item: Item,
    {
        do_append_all(self, iter.into_iter());

        fn do_append_all<I>(sink: &mut Sink, iter: I)
        where
            I: Iterator,
            I::Item: Item,
        {
            for item in iter {
                item.emit(sink);
            }
        }
    }
}

struct Num(u64);

impl Item for Num {
    fn emit(&self, sink: &mut Sink) {
        sink.total = sink.total + self.0;
    }
}

impl<'a, T: Item + ?Sized> Item for &'a T {
    fn emit(&self, sink: &mut Sink) {
        (**self).emit(sink);
    }
}

fn main() {
    let items = vec![Num(1), Num(2)];
    let mut sink = Sink { total: 0 };
    sink.append_all(&items);
    println!("{}", sink.total);
}
