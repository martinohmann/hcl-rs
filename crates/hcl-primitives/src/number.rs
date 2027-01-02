//! HCL number representation.

use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::ops::{Add, Div, Mul, Neg, Rem, Sub};
#[cfg(feature = "serde")]
use serde::de::Unexpected;

enum CoerceResult {
    PosInt(u64, u64),
    // At least one of the integers is a `NegInt`.
    Int(i128, i128),
    Float(f64, f64),
}

// Coerce two numbers to a common type suitable for binary operations.
fn coerce(a: N, b: N) -> CoerceResult {
    match (a, b) {
        (N::PosInt(a), N::PosInt(b)) => CoerceResult::PosInt(a, b),
        (N::PosInt(a), N::NegInt(b)) => CoerceResult::Int(i128::from(a), i128::from(b)),
        (N::NegInt(a), N::PosInt(b)) => CoerceResult::Int(i128::from(a), i128::from(b)),
        (N::NegInt(a), N::NegInt(b)) => CoerceResult::Int(i128::from(a), i128::from(b)),
        (N::Float(a), N::Float(b)) => CoerceResult::Float(a, b),
        (a, b) => CoerceResult::Float(a.to_f64(), b.to_f64()),
    }
}

/// Represents an HCL number.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd)]
pub struct Number {
    n: N,
}

#[derive(Clone, Copy)]
enum N {
    PosInt(u64),
    /// Always less than zero.
    NegInt(i64),
    /// Always finite.
    Float(f64),
}

impl N {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn from_finite_f64(value: f64) -> N {
        // Bounds for integral floats that can be converted to `i64` or `u64` without saturating.
        const I64_MIN: f64 = -9_223_372_036_854_775_808.0;
        const U64_MAX_EXCLUSIVE: f64 = 18_446_744_073_709_551_616.0;

        debug_assert!(value.is_finite());

        #[cfg(feature = "std")]
        let no_fraction = value.fract() == 0.0;

        // `core::f64` does not have the `fract()` method.
        #[cfg(not(feature = "std"))]
        #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
        let no_fraction = value - (value as i64 as f64) == 0.0;

        if no_fraction && (I64_MIN..0.0).contains(&value) {
            N::NegInt(value as i64)
        } else if no_fraction && (0.0..U64_MAX_EXCLUSIVE).contains(&value) {
            N::PosInt(value as u64)
        } else {
            N::Float(value)
        }
    }

    // Converts an integer result, falling back to a float if it does not fit into a `u64` or `i64`.
    fn from_i128(value: i128) -> N {
        if let Ok(value) = u64::try_from(value) {
            N::PosInt(value)
        } else if let Ok(value) = i64::try_from(value) {
            N::NegInt(value)
        } else {
            #[allow(clippy::cast_precision_loss)]
            N::Float(value as f64)
        }
    }

    fn as_i64(&self) -> Option<i64> {
        match *self {
            N::PosInt(n) => i64::try_from(n).ok(),
            N::NegInt(n) => Some(n),
            N::Float(_) => None,
        }
    }

    fn as_u64(&self) -> Option<u64> {
        match *self {
            N::PosInt(n) => Some(n),
            N::NegInt(n) => u64::try_from(n).ok(),
            N::Float(_) => None,
        }
    }

    fn to_f64(self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        match self {
            N::PosInt(n) => n as f64,
            N::NegInt(n) => n as f64,
            N::Float(n) => n,
        }
    }

    fn is_f64(&self) -> bool {
        match self {
            N::Float(_) => true,
            N::PosInt(_) | N::NegInt(_) => false,
        }
    }

    fn is_i64(&self) -> bool {
        match self {
            N::NegInt(_) => true,
            N::PosInt(_) | N::Float(_) => false,
        }
    }

    fn is_u64(&self) -> bool {
        match self {
            N::PosInt(_) => true,
            N::NegInt(_) | N::Float(_) => false,
        }
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn cmp_int_float(int: i128, float: f64) -> Option<Ordering> {
    if float.is_nan() {
        return None;
    }

    // The cast truncates toward zero. If it saturates, it cannot tie a u64 or i64.
    let truncated = float as i128;
    match int.cmp(&truncated) {
        // In a tie, the truncated float converts back exactly, so compare the remainder.
        Ordering::Equal => (truncated as f64).partial_cmp(&float),
        ordering => Some(ordering),
    }
}

impl PartialEq for N {
    fn eq(&self, other: &Self) -> bool {
        self.partial_cmp(other) == Some(Ordering::Equal)
    }
}

// N is `Eq` because we ensure that the wrapped f64 is always finite.
impl Eq for N {}

impl PartialOrd for N {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (*self, *other) {
            (N::PosInt(a), N::PosInt(b)) => a.partial_cmp(&b),
            (N::NegInt(a), N::NegInt(b)) => a.partial_cmp(&b),
            // Compare by value instead of relying on `NegInt` being negative.
            (N::PosInt(a), N::NegInt(b)) => Some(i128::from(a).cmp(&i128::from(b))),
            (N::NegInt(a), N::PosInt(b)) => Some(i128::from(a).cmp(&i128::from(b))),
            (N::Float(a), N::Float(b)) => a.partial_cmp(&b),
            (N::PosInt(a), N::Float(b)) => cmp_int_float(i128::from(a), b),
            (N::NegInt(a), N::Float(b)) => cmp_int_float(i128::from(a), b),
            (N::Float(a), N::PosInt(b)) => cmp_int_float(i128::from(b), a).map(Ordering::reverse),
            (N::Float(a), N::NegInt(b)) => cmp_int_float(i128::from(b), a).map(Ordering::reverse),
        }
    }
}

impl Hash for N {
    fn hash<H>(&self, h: &mut H)
    where
        H: Hasher,
    {
        // Equal numbers can be stored as different variants, so whole numbers are all hashed as
        // `i128`. This also covers the 2 zero representations of floats, +0 and -0.
        match *self {
            N::PosInt(n) => i128::from(n).hash(h),
            N::NegInt(n) => i128::from(n).hash(h),
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_precision_loss,
                clippy::float_cmp
            )]
            N::Float(n) => {
                let int = n as i128;
                if n == int as f64 {
                    int.hash(h);
                } else {
                    n.to_bits().hash(h);
                }
            }
        }
    }
}

impl From<i64> for N {
    fn from(i: i64) -> Self {
        if i < 0 {
            N::NegInt(i)
        } else {
            #[allow(clippy::cast_sign_loss)]
            N::PosInt(i as u64)
        }
    }
}

impl Neg for N {
    type Output = N;

    fn neg(self) -> Self::Output {
        match self {
            N::PosInt(0) => N::PosInt(0),
            N::PosInt(value) if value == i64::MIN.unsigned_abs() => N::NegInt(i64::MIN),
            #[allow(clippy::cast_possible_wrap)]
            N::PosInt(value) if value < i64::MIN.unsigned_abs() => N::NegInt(-(value as i64)),
            // The negated value does not fit into an `i64`, fall back to a float.
            #[allow(clippy::cast_precision_loss)]
            N::PosInt(value) => N::Float(-(value as f64)),
            N::NegInt(value) => N::PosInt(value.unsigned_abs()),
            N::Float(value) => N::Float(-value),
        }
    }
}

impl Add for N {
    type Output = N;

    fn add(self, rhs: Self) -> Self::Output {
        match coerce(self, rhs) {
            CoerceResult::PosInt(a, b) => N::from_i128(i128::from(a) + i128::from(b)),
            CoerceResult::Int(a, b) => N::from_i128(a + b),
            CoerceResult::Float(a, b) => N::from_finite_f64(a + b),
        }
    }
}

impl Sub for N {
    type Output = N;

    fn sub(self, rhs: Self) -> Self::Output {
        match coerce(self, rhs) {
            CoerceResult::PosInt(a, b) => N::from_i128(i128::from(a) - i128::from(b)),
            CoerceResult::Int(a, b) => N::from_i128(a - b),
            CoerceResult::Float(a, b) => N::from_finite_f64(a - b),
        }
    }
}

impl Mul for N {
    type Output = N;

    fn mul(self, rhs: Self) -> Self::Output {
        match coerce(self, rhs) {
            CoerceResult::PosInt(a, b) => match a.checked_mul(b) {
                Some(product) => N::PosInt(product),
                #[allow(clippy::cast_precision_loss)]
                None => N::Float((u128::from(a) * u128::from(b)) as f64),
            },
            CoerceResult::Int(a, b) => N::from_i128(a * b),
            CoerceResult::Float(a, b) => N::from_finite_f64(a * b),
        }
    }
}

impl Div for N {
    type Output = N;

    fn div(self, rhs: Self) -> Self::Output {
        N::from_finite_f64(self.to_f64() / rhs.to_f64())
    }
}

impl Rem for N {
    type Output = N;

    fn rem(self, rhs: Self) -> Self::Output {
        match coerce(self, rhs) {
            // Modulo by zero returns the dividend, as in go-cty.
            CoerceResult::PosInt(a, 0) => N::PosInt(a),
            CoerceResult::PosInt(a, b) => N::PosInt(a % b),
            CoerceResult::Int(a, 0) => N::from_i128(a),
            CoerceResult::Int(a, b) => N::from_i128(a % b),
            CoerceResult::Float(a, 0.0) => N::from_finite_f64(a),
            CoerceResult::Float(a, b) => N::from_finite_f64(a % b),
        }
    }
}

impl Number {
    /// Creates a new `Number` from a `f64`. Returns `None` if the float is infinite or NaN.
    ///
    /// # Example
    ///
    /// ```
    /// # use hcl_primitives::Number;
    /// assert!(Number::from_f64(42.0).is_some());
    /// assert!(Number::from_f64(f64::NAN).is_none());
    /// assert!(Number::from_f64(f64::INFINITY).is_none());
    /// assert!(Number::from_f64(f64::NEG_INFINITY).is_none());
    /// ```
    pub fn from_f64(f: f64) -> Option<Number> {
        if f.is_finite() {
            Some(Number::from_finite_f64(f))
        } else {
            None
        }
    }

    pub(crate) fn from_finite_f64(f: f64) -> Number {
        Number {
            n: N::from_finite_f64(f),
        }
    }

    /// Represents the `Number` as f64 if possible. Returns None otherwise.
    #[inline]
    pub fn as_f64(&self) -> Option<f64> {
        Some(self.n.to_f64())
    }

    /// If the `Number` is an integer, represent it as i64 if possible. Returns None otherwise.
    #[inline]
    pub fn as_i64(&self) -> Option<i64> {
        self.n.as_i64()
    }

    /// If the `Number` is an integer, represent it as u64 if possible. Returns None otherwise.
    #[inline]
    pub fn as_u64(&self) -> Option<u64> {
        self.n.as_u64()
    }

    /// Returns true if the `Number` is a float.
    ///
    /// For any `Number` on which `is_f64` returns true, `as_f64` is guaranteed to return the
    /// float value.
    #[inline]
    pub fn is_f64(&self) -> bool {
        self.n.is_f64()
    }

    /// Returns true if the `Number` is an integer between `i64::MIN` and `i64::MAX`.
    ///
    /// For any `Number` on which `is_i64` returns true, `as_i64` is guaranteed to return the
    /// integer value.
    #[inline]
    pub fn is_i64(&self) -> bool {
        self.n.is_i64()
    }

    /// Returns true if the `Number` is an integer between zero and `u64::MAX`.
    ///
    /// For any `Number` on which `is_u64` returns true, `as_u64` is guaranteed to return the
    /// integer value.
    #[inline]
    pub fn is_u64(&self) -> bool {
        self.n.is_u64()
    }

    // Not public API. Used to generate better deserialization errors in `hcl-rs`.
    #[cfg(feature = "serde")]
    #[doc(hidden)]
    #[cold]
    pub fn unexpected(&self) -> Unexpected<'_> {
        match self.n {
            N::PosInt(v) => Unexpected::Unsigned(v),
            N::NegInt(v) => Unexpected::Signed(v),
            N::Float(v) => Unexpected::Float(v),
        }
    }
}

macro_rules! impl_from_unsigned {
    ($($ty:ty),*) => {
        $(
            impl From<$ty> for Number {
                #[inline]
                fn from(u: $ty) -> Self {
                    Number {
                        #[allow(clippy::cast_lossless)]
                        n: N::PosInt(u as u64)
                    }
                }
            }
        )*
    };
}

macro_rules! impl_from_signed {
    ($($ty:ty),*) => {
        $(
            impl From<$ty> for Number {
                #[inline]
                fn from(i: $ty) -> Self {
                    Number {
                        #[allow(clippy::cast_lossless)]
                        n: N::from(i as i64)
                    }
                }
            }
        )*
    };
}

macro_rules! impl_binary_ops {
    ($($op:ty => $method:ident),*) => {
        $(
            impl $op for Number {
                type Output = Number;

                fn $method(self, rhs: Self) -> Self::Output {
                    Number {
                        n: self.n.$method(rhs.n)
                    }
                }
            }
        )*
    };
}

impl_from_unsigned!(u8, u16, u32, u64, usize);
impl_from_signed!(i8, i16, i32, i64, isize);
impl_binary_ops!(Add => add, Sub => sub, Mul => mul, Div => div, Rem => rem);

impl Neg for Number {
    type Output = Number;

    fn neg(self) -> Self::Output {
        Number { n: -self.n }
    }
}

impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.n {
            N::PosInt(v) => f.write_str(itoa::Buffer::new().format(v)),
            N::NegInt(v) => f.write_str(itoa::Buffer::new().format(v)),
            N::Float(v) => f.write_str(ryu::Buffer::new().format_finite(v)),
        }
    }
}

impl fmt::Debug for Number {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Number({self})")
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Number {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        match self.n {
            N::PosInt(v) => serializer.serialize_u64(v),
            N::NegInt(v) => serializer.serialize_i64(v),
            N::Float(v) => serializer.serialize_f64(v),
        }
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Number {
    fn deserialize<D>(deserializer: D) -> Result<Number, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct NumberVisitor;

        impl serde::de::Visitor<'_> for NumberVisitor {
            type Value = Number;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("an HCL number")
            }

            fn visit_i64<E>(self, value: i64) -> Result<Number, E> {
                Ok(value.into())
            }

            fn visit_u64<E>(self, value: u64) -> Result<Number, E> {
                Ok(value.into())
            }

            fn visit_f64<E>(self, value: f64) -> Result<Number, E>
            where
                E: serde::de::Error,
            {
                Number::from_f64(value).ok_or_else(|| serde::de::Error::custom("not an HCL number"))
            }
        }

        deserializer.deserialize_any(NumberVisitor)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserializer<'de> for Number {
    type Error = super::Error;

    fn deserialize_any<V>(self, visitor: V) -> Result<V::Value, Self::Error>
    where
        V: serde::de::Visitor<'de>,
    {
        match self.n {
            N::PosInt(i) => visitor.visit_u64(i),
            N::NegInt(i) => visitor.visit_i64(i),
            N::Float(f) => visitor.visit_f64(f),
        }
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf option unit unit_struct newtype_struct seq tuple
        tuple_struct enum map struct identifier ignored_any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! float {
        ($f:expr) => {
            Number::from_finite_f64($f)
        };
    }

    macro_rules! int {
        ($i:expr) => {
            Number::from($i)
        };
    }

    macro_rules! assert_op {
        ($expr:expr, $expected:expr, $check:ident) => {
            let result = $expr;
            assert_eq!(result, $expected, "incorrect number op result");
            assert!(result.$check());
        };
    }

    #[test]
    fn neg() {
        assert_op!(-int!(1u64), int!(-1i64), is_i64);
        assert_op!(-float!(1.5), float!(-1.5), is_f64);
        assert_op!(-float!(1.0), int!(-1i64), is_i64);
        assert_op!(-int!(9_223_372_036_854_775_808u64), int!(i64::MIN), is_i64);
        assert_op!(-int!(0u64), int!(0u64), is_u64);
        assert_op!(-int!(i64::MIN), int!(9_223_372_036_854_775_808u64), is_u64);
        assert_op!(
            -int!(9_223_372_036_854_775_809u64),
            float!(-9_223_372_036_854_775_809.0),
            is_f64
        );
        assert_op!(
            -int!(u64::MAX),
            float!(-18_446_744_073_709_551_615.0),
            is_f64
        );
    }

    #[test]
    fn from_finite_f64_out_of_integer_range() {
        assert_op!(float!(1e20), float!(1e20), is_f64);
        assert_op!(float!(-1e20), float!(-1e20), is_f64);
        assert_ne!(float!(1e20), int!(u64::MAX));
        assert_ne!(float!(-1e20), int!(i64::MIN));
        assert_op!(float!(-0.0), int!(0u64), is_u64);
        assert_op!(
            float!(9_223_372_036_854_775_808.0),
            int!(1u64 << 63),
            is_u64
        );
        assert_op!(float!(-9_223_372_036_854_775_808.0), int!(i64::MIN), is_i64);
    }

    #[test]
    fn exact_number_comparison() {
        for (less, greater) in [
            (int!(u64::MAX - 1), int!(u64::MAX)),
            (int!(u64::MAX - 1), float!(18_446_744_073_709_551_616.0)),
            (int!(u64::MAX), float!(18_446_744_073_709_551_616.0)),
            (float!(-9_223_372_036_854_777_856.0), int!(i64::MIN)),
            (int!(-1i64), int!(0u64)),
            (float!(1.5), int!(2u64)),
            (int!(2u64), float!(2.5)),
            (float!(-2.5), int!(-2i64)),
            (int!(-2i64), float!(-1.5)),
            (float!(-1e300), int!(i64::MIN)),
            (int!(u64::MAX), float!(1e300)),
        ] {
            assert_ne!(less, greater);
            assert_eq!(less.partial_cmp(&greater), Some(Ordering::Less));
            assert_eq!(greater.partial_cmp(&less), Some(Ordering::Greater));
        }

        let int = int!(1u64);
        let nan = Number {
            n: N::Float(f64::NAN),
        };
        assert_eq!(int.partial_cmp(&nan), None);
        assert_eq!(nan.partial_cmp(&int), None);
        assert_ne!(int, nan);
    }

    #[test]
    fn equal_numbers_hash_equally() {
        // Tells apart writes of the same bytes as different types, unlike `DefaultHasher`.
        #[derive(Default)]
        struct TypedHasher(u64);

        impl Hasher for TypedHasher {
            fn finish(&self) -> u64 {
                self.0
            }

            fn write(&mut self, bytes: &[u8]) {
                for byte in bytes {
                    self.0 = self.0.wrapping_mul(31).wrapping_add(u64::from(*byte));
                }
            }

            fn write_u64(&mut self, i: u64) {
                self.write(b"u64");
                self.write(&i.to_ne_bytes());
            }

            fn write_i64(&mut self, i: i64) {
                self.write(b"i64");
                self.write(&i.to_ne_bytes());
            }
        }

        let hash = |number: Number| {
            let mut hasher = TypedHasher::default();
            number.hash(&mut hasher);
            hasher.finish()
        };

        for (left, right) in [
            (int!(i64::MIN), -int!(9_223_372_036_854_775_809u64)),
            (
                int!(9_223_372_036_854_777_856u64),
                Number {
                    n: N::Float(9_223_372_036_854_777_856.0),
                },
            ),
            (int!(0u64), Number { n: N::Float(0.0) }),
            (int!(0u64), Number { n: N::Float(-0.0) }),
            (int!(-4i64) % int!(-2i64), int!(0u64)),
            (Number { n: N::NegInt(1) }, int!(1u64)),
        ] {
            assert_eq!(left, right);
            assert_eq!(left.partial_cmp(&right), Some(Ordering::Equal));
            assert_eq!(right.partial_cmp(&left), Some(Ordering::Equal));
            assert_eq!(hash(left), hash(right));
        }
    }

    #[test]
    fn add() {
        assert_op!(int!(1i64) + int!(2u64), int!(3), is_u64);
        assert_op!(float!(1.5) + float!(1.5), int!(3), is_u64);
        assert_op!(float!(1.5) + int!(-1i64), float!(0.5), is_f64);
        assert_op!(int!(-1i64) + int!(-2i64), int!(-3i64), is_i64);
        assert_op!(
            int!(u64::MAX) + int!(1u64),
            float!(18_446_744_073_709_551_616.0),
            is_f64
        );
        assert_op!(
            int!(i64::MIN) + int!(i64::MIN),
            float!(-18_446_744_073_709_551_616.0),
            is_f64
        );
    }

    #[test]
    fn sub() {
        assert_op!(int!(1i64) - int!(2u64), int!(-1i64), is_i64);
        assert_op!(int!(-1i64) - int!(-2i64), int!(1u64), is_u64);
        assert_op!(float!(1.5) - float!(1.5), int!(0), is_u64);
        assert_op!(float!(1.5) - int!(-1i64), float!(2.5), is_f64);
        assert_op!(
            int!(0u64) - int!(9_223_372_036_854_775_808u64),
            int!(i64::MIN),
            is_i64
        );
        assert_op!(
            int!(0u64) - int!(u64::MAX),
            float!(-18_446_744_073_709_551_615.0),
            is_f64
        );
    }

    #[test]
    fn mul() {
        assert_op!(int!(-1i64) * int!(2u64), int!(-2i64), is_i64);
        assert_op!(int!(-1i64) * int!(-2i64), int!(2u64), is_u64);
        assert_op!(float!(1.5) * float!(1.5), float!(2.25), is_f64);
        assert_op!(float!(1.5) * int!(-1i64), float!(-1.5), is_f64);
        assert_op!(
            int!(1u64 << 62) * int!(4u64),
            float!(18_446_744_073_709_551_616.0),
            is_f64
        );
        assert_op!(
            int!(u64::MAX) * int!(u64::MAX),
            float!(3.402_823_669_209_385e38),
            is_f64
        );
        assert_op!(int!(i64::MIN) * int!(-1i64), int!(1u64 << 63), is_u64);
        assert_op!(
            int!(i64::MIN) * int!(i64::MIN),
            float!(8.507_059_173_023_462e37),
            is_f64
        );
    }

    #[test]
    fn div() {
        assert_op!(int!(1u64) / int!(2u64), float!(0.5), is_f64);
        assert_op!(float!(4.1) / float!(2.0), float!(2.05), is_f64);
        assert_op!(int!(4u64) / int!(2u64), int!(2u64), is_u64);
        assert_op!(int!(-4i64) / int!(2u64), int!(-2i64), is_i64);
        assert_op!(float!(4.0) / float!(2.0), int!(2), is_u64);
        assert_op!(float!(-4.0) / float!(2.0), int!(-2), is_i64);
    }

    #[test]
    fn rem() {
        assert_op!(int!(3u64) % int!(2u64), int!(1u64), is_u64);
        assert_op!(
            float!(4.1) % float!(2.0),
            float!(0.099_999_999_999_999_64),
            is_f64
        );
        assert_op!(int!(4u64) % int!(2u64), int!(0u64), is_u64);
        assert_op!(int!(-4i64) % int!(3u64), int!(-1i64), is_i64);
        assert_op!(float!(4.0) % float!(2.0), int!(0), is_u64);
        assert_op!(float!(-4.0) % float!(3.0), int!(-1), is_i64);
        assert_op!(int!(5u64) % int!(0u64), int!(5u64), is_u64);
        assert_op!(int!(-5i64) % int!(0u64), int!(-5i64), is_i64);
        assert_op!(float!(5.5) % int!(0u64), float!(5.5), is_f64);
    }

    #[test]
    fn mixed_sign_integer_ops_are_exact() {
        // Not exactly representable as a float.
        let pos = int!(9_007_199_254_740_993u64);
        let neg = int!(-9_007_199_254_740_993i64);

        assert_op!(int!(-1i64) + pos, int!(9_007_199_254_740_992u64), is_u64);
        assert_op!(int!(1u64) + neg, int!(-9_007_199_254_740_992i64), is_i64);
        assert_op!(pos + neg, int!(0u64), is_u64);
        assert_op!(int!(u64::MAX) + int!(i64::MIN), int!(i64::MAX), is_u64);

        assert_op!(pos - int!(-2i64), int!(9_007_199_254_740_995u64), is_u64);
        assert_op!(neg - int!(2u64), int!(-9_007_199_254_740_995i64), is_i64);
        assert_op!(
            int!(u64::MAX) - int!(-1i64),
            float!(18_446_744_073_709_551_616.0),
            is_f64
        );
        assert_op!(
            int!(i64::MIN) - int!(u64::MAX),
            float!(-27_670_116_110_564_327_423.0),
            is_f64
        );

        assert_op!(pos * int!(-1i64), neg, is_i64);
        assert_op!(neg * int!(1u64), neg, is_i64);
        assert_op!(neg * int!(0u64), int!(0u64), is_u64);
        assert_op!(
            int!(u64::MAX) * int!(i64::MIN),
            float!(-1.701_411_834_604_692_3e38),
            is_f64
        );

        assert_op!(pos % int!(-10i64), int!(3u64), is_u64);
        assert_op!(neg % int!(10u64), int!(-3i64), is_i64);
        assert_op!(neg % int!(0u64), neg, is_i64);
        assert_op!(neg % pos, int!(0u64), is_u64);
        assert_op!(neg % neg, int!(0u64), is_u64);
    }

    #[test]
    fn rem_min_by_minus_one() {
        assert_op!(int!(i64::MIN) % int!(-1i64), int!(0u64), is_u64);
    }

    #[test]
    fn rem_of_negative_integers_is_not_a_negative_zero() {
        assert_op!(int!(-4i64) % int!(-2i64), int!(0u64), is_u64);
    }

    #[test]
    fn rem_by_zero_remainder() {
        let zero = int!(-4i64) % int!(-2i64);
        assert_op!(int!(-5i64) % zero, int!(-5i64), is_i64);
    }

    #[test]
    fn sub_from_zero_remainder() {
        let zero = int!(-4i64) % int!(-2i64);
        assert_op!(zero - int!(i64::MIN), int!(1u64 << 63), is_u64);
    }
}
