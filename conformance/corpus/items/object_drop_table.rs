// kind = "pass"
// stdout = "8 16 0\nfree dial 9\nfree gauge 4\ndone\n"
// exit = 0
//
// A hand-written vtable whose `object_drop` field is a generic function's
// instantiation (`object_drop::<Dial>`), built in a struct literal the way
// `anyhow` builds its own table. Three failures are visible in the stream:
//
//   - a path with a turbofish and no call is what this row stopped refusing, so
//     the build reaching `main` at all is half of what it pins;
//   - the widths come from `size_of::<E>()` inside each instantiation, so one
//     address standing for every instantiation cannot print `8 16 0` — it could
//     only print one number three times, or fail to link;
//   - each concrete `Drop` prints its own payload (`free dial 9`, `free gauge 4`),
//     so a table that named the wrong type's dropper prints the wrong value, and a
//     release that ran twice prints a line twice or frees a block twice.
//
// `Marker` has no bytes, so its box holds the alignment word rather than a block:
// the zero-sized payload in the same table is the release that must be nothing at
// all. The object is held as a raw pointer rather than `NonNull` so the row reads
// the same under both backends: `Option<NonNull<..>>` names two instantiations of
// the option's def under the LLVM text arm and clang rejects the module for it —
// a wall of that arm's own, reproduced by master's own binary, and not what this
// row is about.
//
// Verified under valgrind's full leak check against the build that passes it: 11
// allocs, 11 frees, 0 errors, 0 bytes in use at exit. The same program under rustc
// prints these bytes and exits 0, and the LLVM text arm prints them too.
// ---
use std::mem::size_of;

struct Slot<E> {
    value: E,
}

#[repr(transparent)]
struct Own {
    ptr: *mut Slot<()>,
}

impl Copy for Own {}

impl Clone for Own {
    fn clone(&self) -> Self {
        *self
    }
}

struct VTable {
    object_drop: unsafe fn(Own),
    width: unsafe fn(Own) -> i64,
}

trait Released {
    unsafe fn release(own: Own);
}

struct Dial {
    degrees: i64,
}

struct Gauge {
    reading: i64,
    scale: i64,
}

struct Marker;

impl Released for Dial {
    unsafe fn release(own: Own) {
        let _ = Box::from_raw(own.ptr.cast::<Slot<Dial>>());
    }
}

impl Released for Gauge {
    unsafe fn release(own: Own) {
        let _ = Box::from_raw(own.ptr.cast::<Slot<Gauge>>());
    }
}

impl Released for Marker {
    unsafe fn release(own: Own) {
        let _ = Box::from_raw(own.ptr.cast::<Slot<Marker>>());
    }
}

impl Drop for Dial {
    fn drop(&mut self) {
        println!("free dial {}", self.degrees);
    }
}

impl Drop for Gauge {
    fn drop(&mut self) {
        println!("free gauge {}", self.reading);
    }
}

unsafe fn object_drop<E: Released>(own: Own) {
    E::release(own);
}

unsafe fn width_of<E>(own: Own) -> i64 {
    let _ = own;
    size_of::<E>() as i64
}

fn own_of<E>(value: E) -> Own {
    let slot: Box<Slot<E>> = Box::new(Slot { value });
    Own { ptr: Box::into_raw(slot).cast::<Slot<()>>() }
}

fn main() {
    let dial = &VTable { object_drop: object_drop::<Dial>, width: width_of::<Dial> };
    let gauge = &VTable { object_drop: object_drop::<Gauge>, width: width_of::<Gauge> };
    let marker = &VTable { object_drop: object_drop::<Marker>, width: width_of::<Marker> };
    let own_a = own_of(Dial { degrees: 9 });
    let own_b = own_of(Gauge { reading: 4, scale: 2 });
    let own_c = own_of(Marker);
    let widths = unsafe { ((dial.width)(own_a), (gauge.width)(own_b), (marker.width)(own_c)) };
    println!("{} {} {}", widths.0, widths.1, widths.2);
    unsafe { (dial.object_drop)(own_a) };
    unsafe { (gauge.object_drop)(own_b) };
    unsafe { (marker.object_drop)(own_c) };
    println!("done");
}
