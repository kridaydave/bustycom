// kind = "pass"
// stdout = "borrowed\n9 2\n"
// exit = 0
//
// The floor items rustc declares in `core` and this build declared only under
// `std`: `core::cell`'s names (`UnsafeCell`, the seventh, is used by
// `items/core_cell_place`), `core::panic::Location`, `core::time::Duration`
// and `core::str`'s `Split`, `Utf8Error` and `from_utf8`. Each of them answered at
// `std::…` and was refused at `core::…` — "`core::cell` ships as a module and `Cell`
// is not built in it yet" — for the same reason the `std::ops` traits refused the
// other way round: rustc ships `core`'s declaration to `std` as a re-export, this
// build declared it in `std` and wrote no `core` path for it. The names bind the def
// `std` holds rather than a second declaration, so `core::time::Duration` and
// `std::time::Duration` are one type and not two.
//
// `Cell`, `RefCell` and `Duration` are then used, not merely imported: a row that
// imported the name and answered nothing would pass a `use`-only case.
// ---
use core::cell::{BorrowError, BorrowMutError, Cell, Ref, RefCell, RefMut};
use core::panic::Location;
use core::str::{from_utf8, Split, Utf8Error};
use core::time::Duration;

fn main() {
    let counted = Cell::new(7u32);
    counted.set(9);
    let shared = RefCell::new(3u32);
    match shared.try_borrow() {
        Ok(_) => println!("borrowed"),
        Err(_) => println!("poisoned"),
    }
    println!("{} {}", counted.get(), Duration::from_millis(2).subsec_millis());
    let _ = counted.get();
    let _ = shared.borrow();
}
