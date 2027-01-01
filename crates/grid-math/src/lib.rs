//! Sines, powers and the like for the simulation, with the same bits on every system.
//!
//! The standard library passes `f32::sin`, `f64::powf` and the others on to the platform's C
//! library, and Windows, glibc, macOS and Android round them differently (F1382: up to 16% of the
//! inputs differ by 1 ulp). A race is a feedback loop, so one such bit makes it another race.
//! [`SimMath`] runs the pure-Rust `libm` crate instead: only additions, multiplications,
//! divisions, square roots and integer work, which IEEE 754 defines to the last bit.
//!
//! The methods have names of their own because Rust prefers a type's own `sin` to a trait's.
//! `tools/check_sim_math.py` refuses the standard ones in the simulation's files.

/// The functions of the platform's maths library, computed by the `libm` crate.
pub trait SimMath: Copy {
    fn sim_sin(self) -> Self;
    fn sim_cos(self) -> Self;
    fn sim_tan(self) -> Self;
    fn sim_asin(self) -> Self;
    fn sim_acos(self) -> Self;
    fn sim_atan(self) -> Self;
    /// The angle of (`x`, `self`), as `f32::atan2`.
    fn sim_atan2(self, x: Self) -> Self;
    fn sim_powf(self, exponent: Self) -> Self;
    fn sim_hypot(self, other: Self) -> Self;
    /// Sine and cosine, in this order.
    #[inline]
    fn sim_sin_cos(self) -> (Self, Self) {
        (self.sim_sin(), self.sim_cos())
    }
}

macro_rules! sim_math {
    ($t:ty, $sin:ident, $cos:ident, $tan:ident, $asin:ident, $acos:ident, $atan:ident, $atan2:ident, $pow:ident, $hypot:ident) => {
        impl SimMath for $t {
            #[inline]
            fn sim_sin(self) -> Self {
                libm::$sin(self)
            }
            #[inline]
            fn sim_cos(self) -> Self {
                libm::$cos(self)
            }
            #[inline]
            fn sim_tan(self) -> Self {
                libm::$tan(self)
            }
            #[inline]
            fn sim_asin(self) -> Self {
                libm::$asin(self)
            }
            #[inline]
            fn sim_acos(self) -> Self {
                libm::$acos(self)
            }
            #[inline]
            fn sim_atan(self) -> Self {
                libm::$atan(self)
            }
            #[inline]
            fn sim_atan2(self, x: Self) -> Self {
                libm::$atan2(self, x)
            }
            #[inline]
            fn sim_powf(self, exponent: Self) -> Self {
                libm::$pow(self, exponent)
            }
            #[inline]
            fn sim_hypot(self, other: Self) -> Self {
                libm::$hypot(self, other)
            }
        }
    };
}
sim_math!(
    f32, sinf, cosf, tanf, asinf, acosf, atanf, atan2f, powf, hypotf
);
sim_math!(f64, sin, cos, tan, asin, acos, atan, atan2, pow, hypot);

#[cfg(test)]
mod tests {
    use super::*;

    /// Inputs per function: enough for every branch, a fraction of a second in a release build.
    const INPUTS: u64 = 200_000;

    /// Numbers in `[0, 1)` from a fixed series (SplitMix64).
    fn unit(state: &mut u64) -> f64 {
        *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = *state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// FNV-1a over the result bits of `f` for inputs from `-reach` to `reach`.
    fn digest(reach: f64, f: impl Fn(f64, f64) -> u64) -> u64 {
        let mut state = 1;
        (0..INPUTS).fold(0xcbf2_9ce4_8422_2325, |hash, _| {
            let (a, b) = (unit(&mut state), unit(&mut state));
            let bits = f((2. * a - 1.) * reach, (2. * b - 1.) * reach);
            bits.to_le_bytes().iter().fold(hash, |h, &x| {
                (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3)
            })
        })
    }

    /// The digests of every function; the same list has to come out on every system.
    fn digests() -> Vec<(&'static str, u64)> {
        macro_rules! both {
            ($($name:literal, $reach:expr, |$a:ident, $b:ident| $e:expr;)*) => {
                vec![$(
                    (concat!($name, " f32"), digest($reach, |a, b| { let ($a, $b) = (a as f32, b as f32); let _ = $b; $e.to_bits().into() })),
                    (concat!($name, " f64"), digest($reach, |$a, $b| { let _ = $b; $e.to_bits() })),
                )*]
            };
        }
        both![
            "sin", 100., |a, b| a.sim_sin();
            "sin far", 1e7, |a, b| a.sim_sin();
            "cos", 100., |a, b| a.sim_cos();
            "tan", 100., |a, b| a.sim_tan();
            "asin", 1., |a, b| a.sim_asin();
            "acos", 1., |a, b| a.sim_acos();
            "atan", 50., |a, b| a.sim_atan();
            "atan2", 50., |a, b| a.sim_atan2(b);
            "powf", 20., |a, b| a.abs().sim_powf(b);
            "hypot", 300., |a, b| a.sim_hypot(b);
        ]
    }

    #[test]
    fn every_system_gets_the_same_bits() {
        let got: Vec<String> = digests()
            .iter()
            .map(|(n, d)| format!("{n} {d:016x}"))
            .collect();
        assert_eq!(got.join("\n"), EXPECTED.trim());
    }

    /// Written down on x86-64 Linux. A change here is a change of every race on every system.
    const EXPECTED: &str = "
sin f32 7deb65c303bd16e3
sin f64 455283be865818bf
sin far f32 11ca409c7a9f8192
sin far f64 46ca8cf2abc8d691
cos f32 087f997e946d009e
cos f64 cfe2f6b5f43ce2fd
tan f32 9448dfdba35c4fb4
tan f64 818859f1bcdb8ff3
asin f32 6a89629dd81e630f
asin f64 9b41c95e9317b284
acos f32 8fe842637268ba8f
acos f64 7d0328ee13b985f2
atan f32 6e79d43e4c449331
atan f64 1d8cf9c856e94852
atan2 f32 7a325cd6aff5aff3
atan2 f64 f356cf3fbe3c39ab
powf f32 b24dac750f0e1663
powf f64 699568c7f7af8e96
hypot f32 44d8168d274966e0
hypot f64 661b3debcc57e898
";

    #[test]
    fn close_to_the_platform() {
        let mut state = 7;
        for _ in 0..10_000 {
            let (a, b) = (unit(&mut state) * 2. - 1., unit(&mut state) * 2. - 1.);
            let near = |x: f64, y: f64| {
                assert!((x - y).abs() <= 1e-12 * y.abs().max(1.), "{a} {b}: {x} {y}")
            };
            near((a * 9.).sim_sin(), (a * 9.).sin());
            near((a * 9.).sim_sin_cos().1, (a * 9.).cos());
            near(a.sim_tan(), a.tan());
            near(a.sim_asin(), a.asin());
            near(a.sim_acos(), a.acos());
            near(a.sim_atan(), a.atan());
            near(a.sim_atan2(b), a.atan2(b));
            near(a.abs().sim_powf(b.abs()), a.abs().powf(b.abs()));
            near(a.sim_hypot(b), a.hypot(b));
        }
    }
}
