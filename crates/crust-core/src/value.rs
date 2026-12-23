//! Types de valeurs, analyse de la saisie et conversion en octets.

use crate::{Error, Result};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueType {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
    F32,
    F64,
}

impl ValueType {
    pub const ALL: [ValueType; 10] = [
        ValueType::U8,
        ValueType::I8,
        ValueType::U16,
        ValueType::I16,
        ValueType::U32,
        ValueType::I32,
        ValueType::U64,
        ValueType::I64,
        ValueType::F32,
        ValueType::F64,
    ];

    /// Taille en octets.
    pub fn size(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 | Self::F32 => 4,
            Self::U64 | Self::I64 | Self::F64 => 8,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::I8 => "i8",
            Self::U16 => "u16",
            Self::I16 => "i16",
            Self::U32 => "u32",
            Self::I32 => "i32",
            Self::U64 => "u64",
            Self::I64 => "i64",
            Self::F32 => "f32",
            Self::F64 => "f64",
        }
    }

    pub fn is_float(self) -> bool {
        matches!(self, Self::F32 | Self::F64)
    }

    /// Analyse un nom de type (`i32`, `F32`, ...), insensible à la casse.
    pub fn parse(s: &str) -> Result<Self> {
        let lower = s.trim().to_ascii_lowercase();
        Self::ALL
            .into_iter()
            .find(|t| t.name() == lower)
            .ok_or_else(|| Error::UnknownType(s.to_string()))
    }
}

impl fmt::Display for ValueType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Value {
    U8(u8),
    I8(i8),
    U16(u16),
    I16(i16),
    U32(u32),
    I32(i32),
    U64(u64),
    I64(i64),
    F32(f32),
    F64(f64),
}

impl Value {
    pub fn value_type(&self) -> ValueType {
        match self {
            Self::U8(_) => ValueType::U8,
            Self::I8(_) => ValueType::I8,
            Self::U16(_) => ValueType::U16,
            Self::I16(_) => ValueType::I16,
            Self::U32(_) => ValueType::U32,
            Self::I32(_) => ValueType::I32,
            Self::U64(_) => ValueType::U64,
            Self::I64(_) => ValueType::I64,
            Self::F32(_) => ValueType::F32,
            Self::F64(_) => ValueType::F64,
        }
    }

    /// Analyse une saisie : décimal, hexa `0x..` (entiers), négatifs.
    pub fn parse(ty: ValueType, input: &str) -> Result<Self> {
        let s = input.trim();
        if s.is_empty() {
            return Err(Error::InvalidValue("saisie vide".into()));
        }
        if ty.is_float() {
            let bad = || Error::InvalidValue(format!("« {s} » n'est pas un nombre {ty} valide"));
            return match ty {
                ValueType::F32 => {
                    let v: f32 = s.parse().map_err(|_| bad())?;
                    if v.is_finite() {
                        Ok(Self::F32(v))
                    } else {
                        Err(bad())
                    }
                }
                _ => {
                    let v: f64 = s.parse().map_err(|_| bad())?;
                    if v.is_finite() {
                        Ok(Self::F64(v))
                    } else {
                        Err(bad())
                    }
                }
            };
        }
        let n = parse_integer(s)?;
        let overflow =
            || Error::InvalidValue(format!("« {s} » est hors limites pour le type {ty}"));
        Ok(match ty {
            ValueType::U8 => Self::U8(n.try_into().map_err(|_| overflow())?),
            ValueType::I8 => Self::I8(n.try_into().map_err(|_| overflow())?),
            ValueType::U16 => Self::U16(n.try_into().map_err(|_| overflow())?),
            ValueType::I16 => Self::I16(n.try_into().map_err(|_| overflow())?),
            ValueType::U32 => Self::U32(n.try_into().map_err(|_| overflow())?),
            ValueType::I32 => Self::I32(n.try_into().map_err(|_| overflow())?),
            ValueType::U64 => Self::U64(n.try_into().map_err(|_| overflow())?),
            ValueType::I64 => Self::I64(n.try_into().map_err(|_| overflow())?),
            ValueType::F32 | ValueType::F64 => unreachable!("flottants traités plus haut"),
        })
    }

    /// Octets little-endian.
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::U8(v) => v.to_le_bytes().to_vec(),
            Self::I8(v) => v.to_le_bytes().to_vec(),
            Self::U16(v) => v.to_le_bytes().to_vec(),
            Self::I16(v) => v.to_le_bytes().to_vec(),
            Self::U32(v) => v.to_le_bytes().to_vec(),
            Self::I32(v) => v.to_le_bytes().to_vec(),
            Self::U64(v) => v.to_le_bytes().to_vec(),
            Self::I64(v) => v.to_le_bytes().to_vec(),
            Self::F32(v) => v.to_le_bytes().to_vec(),
            Self::F64(v) => v.to_le_bytes().to_vec(),
        }
    }

    /// Reconstruit une valeur depuis des octets little-endian ; la longueur
    /// doit être exactement `ty.size()`.
    pub fn from_bytes(ty: ValueType, bytes: &[u8]) -> Result<Self> {
        if bytes.len() != ty.size() {
            return Err(Error::InvalidValue(format!(
                "{} octets fournis, {} attendus pour {ty}",
                bytes.len(),
                ty.size()
            )));
        }
        fn arr<const N: usize>(b: &[u8]) -> [u8; N] {
            let mut a = [0u8; N];
            a.copy_from_slice(b);
            a
        }
        Ok(match ty {
            ValueType::U8 => Self::U8(bytes[0]),
            ValueType::I8 => Self::I8(i8::from_le_bytes(arr(bytes))),
            ValueType::U16 => Self::U16(u16::from_le_bytes(arr(bytes))),
            ValueType::I16 => Self::I16(i16::from_le_bytes(arr(bytes))),
            ValueType::U32 => Self::U32(u32::from_le_bytes(arr(bytes))),
            ValueType::I32 => Self::I32(i32::from_le_bytes(arr(bytes))),
            ValueType::U64 => Self::U64(u64::from_le_bytes(arr(bytes))),
            ValueType::I64 => Self::I64(i64::from_le_bytes(arr(bytes))),
            ValueType::F32 => Self::F32(f32::from_le_bytes(arr(bytes))),
            ValueType::F64 => Self::F64(f64::from_le_bytes(arr(bytes))),
        })
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::U8(v) => write!(f, "{v}"),
            Self::I8(v) => write!(f, "{v}"),
            Self::U16(v) => write!(f, "{v}"),
            Self::I16(v) => write!(f, "{v}"),
            Self::U32(v) => write!(f, "{v}"),
            Self::I32(v) => write!(f, "{v}"),
            Self::U64(v) => write!(f, "{v}"),
            Self::I64(v) => write!(f, "{v}"),
            Self::F32(v) => write!(f, "{v}"),
            Self::F64(v) => write!(f, "{v}"),
        }
    }
}

/// Entier décimal ou hexadécimal (`0x`), avec signe optionnel.
fn parse_integer(s: &str) -> Result<i128> {
    let bad = || Error::InvalidValue(format!("« {s} » n'est pas un entier valide"));
    let (neg, rest) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let magnitude = if let Some(h) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
        u128::from_str_radix(h, 16).map_err(|_| bad())?
    } else {
        if !rest.chars().all(|c| c.is_ascii_digit()) {
            return Err(bad());
        }
        rest.parse::<u128>().map_err(|_| bad())?
    };
    let n = i128::try_from(magnitude).map_err(|_| bad())?;
    Ok(if neg { -n } else { n })
}

/// Analyse une adresse : `0x7ff...` ou hexa sans préfixe.
pub fn parse_address(s: &str) -> Result<usize> {
    let t = s.trim();
    let digits = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    if digits.is_empty() {
        return Err(Error::InvalidAddress(s.to_string()));
    }
    usize::from_str_radix(digits, 16).map_err(|_| Error::InvalidAddress(s.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(ty: ValueType, s: &str) -> Result<Value> {
        Value::parse(ty, s)
    }

    #[test]
    fn parse_types() {
        assert_eq!(ValueType::parse("i32").unwrap(), ValueType::I32);
        assert_eq!(ValueType::parse(" F64 ").unwrap(), ValueType::F64);
        assert!(ValueType::parse("string").is_err());
        for t in ValueType::ALL {
            assert_eq!(ValueType::parse(t.name()).unwrap(), t);
        }
    }

    #[test]
    fn decimal_and_hex() {
        assert_eq!(p(ValueType::I32, "999").unwrap(), Value::I32(999));
        assert_eq!(p(ValueType::U32, "0xFF").unwrap(), Value::U32(255));
        assert_eq!(p(ValueType::U8, "0Xff").unwrap(), Value::U8(255));
        assert_eq!(p(ValueType::I32, "-5").unwrap(), Value::I32(-5));
        assert_eq!(p(ValueType::I32, "-0x10").unwrap(), Value::I32(-16));
        assert_eq!(p(ValueType::I64, " +42 ").unwrap(), Value::I64(42));
    }

    #[test]
    fn overflow_is_error() {
        assert!(p(ValueType::U8, "256").is_err());
        assert!(p(ValueType::I8, "-129").is_err());
        assert!(p(ValueType::U32, "-1").is_err());
        assert!(p(ValueType::I32, "2147483648").is_err());
        assert!(p(ValueType::U64, "18446744073709551616").is_err());
        assert_eq!(
            p(ValueType::U64, "18446744073709551615").unwrap(),
            Value::U64(u64::MAX)
        );
        assert_eq!(
            p(ValueType::I64, "-9223372036854775808").unwrap(),
            Value::I64(i64::MIN)
        );
        assert!(p(ValueType::U16, "0x10000").is_err());
    }

    #[test]
    fn invalid_input() {
        assert!(p(ValueType::I32, "").is_err());
        assert!(p(ValueType::I32, "abc").is_err());
        assert!(p(ValueType::I32, "1.5").is_err());
        assert!(p(ValueType::I32, "0x").is_err());
        assert!(p(ValueType::I32, "--1").is_err());
        assert!(p(ValueType::F32, "abc").is_err());
        assert!(p(ValueType::F32, "1e50").is_err());
        assert!(p(ValueType::F64, "nan").is_err());
    }

    #[test]
    fn floats() {
        assert_eq!(p(ValueType::F32, "1.5").unwrap(), Value::F32(1.5));
        assert_eq!(p(ValueType::F64, "-2.25e2").unwrap(), Value::F64(-225.0));
        assert_eq!(p(ValueType::F32, "3").unwrap(), Value::F32(3.0));
    }

    #[test]
    fn bytes_roundtrip() {
        for s in ["0", "1", "100"] {
            for t in ValueType::ALL {
                let v = Value::parse(t, s).unwrap();
                let b = v.to_bytes();
                assert_eq!(b.len(), t.size());
                assert_eq!(Value::from_bytes(t, &b).unwrap(), v);
                assert_eq!(v.value_type(), t);
            }
        }
    }

    #[test]
    fn little_endian() {
        assert_eq!(Value::I32(999).to_bytes(), vec![0xE7, 0x03, 0, 0]);
        assert_eq!(Value::U16(0x1234).to_bytes(), vec![0x34, 0x12]);
        assert_eq!(
            Value::from_bytes(ValueType::I32, &[0xFF, 0xFF, 0xFF, 0xFF]).unwrap(),
            Value::I32(-1)
        );
        assert_eq!(Value::F32(1.5).to_bytes(), 1.5f32.to_le_bytes().to_vec());
    }

    #[test]
    fn from_bytes_wrong_length() {
        assert!(Value::from_bytes(ValueType::I32, &[1, 2]).is_err());
        assert!(Value::from_bytes(ValueType::U8, &[]).is_err());
    }

    #[test]
    fn addresses() {
        assert_eq!(parse_address("0x7ff600001000").unwrap(), 0x7ff6_0000_1000);
        assert_eq!(parse_address("7FF600001000").unwrap(), 0x7ff6_0000_1000);
        assert_eq!(parse_address(" 0X10 ").unwrap(), 16);
        assert!(parse_address("").is_err());
        assert!(parse_address("0x").is_err());
        assert!(parse_address("0xZZ").is_err());
        assert!(parse_address("-1").is_err());
    }

    #[test]
    fn display() {
        assert_eq!(Value::I32(-3).to_string(), "-3");
        assert_eq!(Value::F32(1.5).to_string(), "1.5");
        assert_eq!(ValueType::F32.to_string(), "f32");
    }
}
