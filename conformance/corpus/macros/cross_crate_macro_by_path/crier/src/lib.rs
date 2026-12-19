pub fn helper() -> i64 {
    41
}

#[macro_export]
macro_rules! say {
    () => {
        7
    };
    ($e:expr) => {
        $e + 1
    };
}

// The shape `anyhow::bail!` is: an exported macro whose arm reaches a second
// exported macro of its own crate by *path* — `$crate::__inner!`, which a
// dependent's expansion carries as `::crier::__inner!`.
#[macro_export]
macro_rules! __inner {
    ($e:expr) => {
        $e * 2
    };
}

#[macro_export]
macro_rules! twice {
    ($e:expr) => {
        $crate::__inner!($e)
    };
}

// Items written where the call stands, directly and one level in through
// `$crate` — the item-position spelling of the same path.
#[macro_export]
macro_rules! def_fn {
    ($name:ident, $v:expr) => {
        pub fn $name() -> i64 {
            $v
        }
    };
}

#[macro_export]
macro_rules! __inner_item {
    ($name:ident, $v:expr) => {
        pub fn $name() -> i64 {
            $v
        }
    };
}

#[macro_export]
macro_rules! def_fn_via_crate {
    ($name:ident, $v:expr) => {
        $crate::__inner_item!($name, $v);
    };
}

// An item of an `impl` block, invoked by path from the dependent.
#[macro_export]
macro_rules! def_method {
    ($name:ident) => {
        pub fn $name(&self) -> i64 {
            12
        }
    };
}

// An invocation whose arguments are a type and a path rather than literals.
#[macro_export]
macro_rules! call_through {
    ($t:ty, $f:path) => {
        ($f as fn() -> $t)()
    };
}
