#![allow(dead_code)]

pub mod data;

pub trait Scalar:
    Copy
    + Default
    + std::ops::Add<Output = Self>
    + std::ops::Sub<Output = Self>
    + std::ops::Mul<Output = Self>
    + std::ops::Div<Output = Self>
    + PartialOrd
{
    fn from_f64(v: f64) -> Self;
    fn zero() -> Self {
        Self::from_f64(0.0)
    }
}

impl Scalar for f64 {
    fn from_f64(v: f64) -> Self {
        v
    }
}

impl Scalar for f32 {
    fn from_f64(v: f64) -> Self {
        v as f32
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3<T> {
    pub x: T,
    pub y: T,
    pub z: T,
}

impl<T: Scalar> Vec3<T> {
    pub fn new(x: T, y: T, z: T) -> Self {
        Self { x, y, z }
    }

    pub fn splat(v: f64) -> Self {
        Self::new(T::from_f64(v), T::from_f64(v), T::from_f64(v))
    }

    pub fn dot(self, other: Self) -> T {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn norm2(self) -> T {
        self.dot(self)
    }

    pub fn scale(self, k: T) -> Self {
        Self::new(self.x * k, self.y * k, self.z * k)
    }
}

impl<T: Scalar> std::ops::Add for Vec3<T> {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl<T: Scalar + std::ops::AddAssign> std::ops::AddAssign for Vec3<T> {
    fn add_assign(&mut self, rhs: Self) {
        self.x += rhs.x;
        self.y += rhs.y;
        self.z += rhs.z;
    }
}

pub trait Body {
    fn position(&self) -> Vec3<f64>;
    fn mass(&self) -> f64;

    fn kinetic_energy(&self) -> f64 {
        0.5 * self.mass() * self.position().norm2()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub p: Vec3<f64>,
    pub v: Vec3<f64>,
    pub m: f64,
}

impl Body for Particle {
    fn position(&self) -> Vec3<f64> {
        self.p
    }
    fn mass(&self) -> f64 {
        self.m
    }
}

macro_rules! family {
    ($name:ident, $seed:expr, $ty:ty) => {
        pub mod $name {
            use super::Vec3;
            use std::collections::{BTreeMap, HashMap};
            use std::fmt::Write as _;

            #[derive(Clone, Copy, Debug, PartialEq)]
            pub struct Point {
                pub p: Vec3<$ty>,
                pub w: $ty,
            }

            impl Point {
                pub fn new(i: usize) -> Self {
                    let s = i as $ty;
                    Self {
                        p: Vec3::new(s * (0.25 as $ty), s * (0.5 as $ty), s * (0.75 as $ty)),
                        w: (0.125 as $ty) + s,
                    }
                }

                pub fn weighted(&self) -> $ty {
                    self.p.norm2() * self.w
                }
            }

            pub struct Field<const N: usize> {
                pub values: [$ty; N],
                pub bias: $ty,
            }

            impl<const N: usize> Field<N> {
                pub fn new(seed: $ty) -> Self {
                    let mut values = [seed; N];
                    let mut i = 0;
                    while i < N {
                        values[i] = seed + (i as $ty) * (0.5 as $ty);
                        i += 1;
                    }
                    Self { values, bias: seed }
                }

                pub fn energy(&self) -> $ty {
                    let mut total = self.bias;
                    for v in self.values {
                        total = total + v * v;
                    }
                    total
                }
            }

            pub trait Kernel {
                fn eval(&self, x: $ty) -> $ty;

                fn norm2(&self, x: $ty) -> $ty {
                    let y = self.eval(x);
                    y * y
                }
            }

            pub struct Poly<const N: usize> {
                pub c: [$ty; N],
            }

            impl<const N: usize> Kernel for Poly<N> {
                fn eval(&self, x: $ty) -> $ty {
                    let mut acc = 0.0 as $ty;
                    let mut i = 0;
                    while i < N {
                        acc = acc * x + self.c[i];
                        i += 1;
                    }
                    acc
                }
            }

            pub fn sweep<const N: usize>(n: usize) -> ($ty, usize) {
                let mut field = Field::<N>::new(($seed as $ty) + (0.5 as $ty));
                let kernel = Poly::<4> {
                    c: [1.0 as $ty, 0.5 as $ty, 0.25 as $ty, 0.125 as $ty],
                };
                let mut acc = 0.0 as $ty;
                let mut index = BTreeMap::new();
                let mut seen = HashMap::new();

                for i in 0..n {
                    let x = (i as $ty) * (0.001 as $ty);
                    let v = field.values[i % N] + kernel.eval(x);
                    field.values[(i * 7) % N] = v * (0.5 as $ty);
                    acc = acc + field.energy().abs() + kernel.norm2(x);
                    if i % 17 == 0 {
                        index.insert(i, v);
                    }
                    if i % 23 == 0 {
                        *seen.entry(i % 97).or_insert(0.0 as $ty) += v;
                    }
                }

                let p = Point::new(n % 31);
                let tail = p.weighted() + index.values().copied().sum::<$ty>();
                (acc + tail + field.energy(), index.len() + seen.len())
            }

            pub fn render(n: usize) -> String {
                let mut out = String::new();
                let p = Point::new(n);
                let _ = writeln!(out, "{}: {:.3} {:.3}", stringify!($name), p.p.x, p.w);
                for i in 0..(n % 8) {
                    let _ = writeln!(out, "  {} -> {}", i, p.p.y + i as $ty);
                }
                out
            }
        }
    };
}

family!(alpha, 0.1, f64);
family!(beta, 0.2, f64);
family!(gamma, 0.3, f64);
family!(delta, 0.4, f64);
family!(epsilon, 0.5, f64);
family!(zeta, 0.6, f64);
family!(eta, 0.7, f64);
family!(theta, 0.8, f64);
family!(iota, 0.9, f64);
family!(kappa, 1.1, f64);
family!(lambda, 1.2, f64);
family!(mu, 1.3, f64);
family!(nu, 0.15, f32);
family!(xi, 0.25, f32);
family!(omicron, 0.35, f32);
family!(pi, 0.45, f32);

pub fn run_all(n: usize) -> (f64, usize) {
    let mut total = 0.0;
    let mut count = 0;
    macro_rules! run {
        ($m:ident) => {{
            let (v, c) = $m::sweep::<8>(n);
            total += v as f64;
            count += c;
        }};
    }
    run!(alpha);
    run!(beta);
    run!(gamma);
    run!(delta);
    run!(epsilon);
    run!(zeta);
    run!(eta);
    run!(theta);
    run!(iota);
    run!(kappa);
    run!(lambda);
    run!(mu);
    run!(nu);
    run!(xi);
    run!(omicron);
    run!(pi);
    (total, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families_produce_finite_numbers() {
        let (v, n) = run_all(64);
        assert!(v.is_finite());
        assert!(n > 0);
    }
}
