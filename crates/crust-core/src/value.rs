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

// ---------------------------------------------------------------------------
// Types de scan étendus : chaînes, suite d'octets, « tous les entiers ».
// ---------------------------------------------------------------------------

/// Type de donnée recherchée par le scanner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanType {
    /// Un type numérique précis.
    Num(ValueType),
    /// Tous les entiers (1, 2, 4 et 8 octets) en une seule passe.
    AllInts,
    Utf8,
    Utf16,
    /// Suite d'octets, avec jokers `??` possibles.
    Bytes,
}

impl ScanType {
    /// Analyse un nom : `i32`, `ints`, `utf8`, `utf16`, `bytes`...
    pub fn parse(s: &str) -> Result<Self> {
        let lower = s.trim().to_ascii_lowercase();
        Ok(match lower.as_str() {
            "ints" | "int" | "all" | "allints" | "entiers" => Self::AllInts,
            "utf8" | "string" | "str" | "texte" => Self::Utf8,
            "utf16" | "wstring" => Self::Utf16,
            "bytes" | "aob" | "octets" => Self::Bytes,
            _ => Self::Num(ValueType::parse(s)?),
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Num(t) => t.name(),
            Self::AllInts => "ints",
            Self::Utf8 => "utf8",
            Self::Utf16 => "utf16",
            Self::Bytes => "bytes",
        }
    }

    pub fn is_text(self) -> bool {
        matches!(self, Self::Utf8 | Self::Utf16 | Self::Bytes)
    }

    /// Alignement par défaut en octets.
    pub fn default_alignment(self) -> usize {
        match self {
            Self::Num(t) => t.size(),
            Self::AllInts => 1, // chaque sous-type garde le sien, voir le scanner
            Self::Utf8 | Self::Bytes => 1,
            Self::Utf16 => 2,
        }
    }

    /// Convertit une saisie en octets (valeur à écrire) : nombre, texte ou octets exacts.
    pub fn encode(self, input: &str) -> Result<Vec<u8>> {
        match self {
            Self::Num(t) => Ok(Value::parse(t, input)?.to_bytes()),
            Self::AllInts => Err(Error::InvalidValue(
                "« ints » n'est pas un type d'écriture".into(),
            )),
            Self::Utf8 | Self::Utf16 => Ok(Needle::parse(self, input)?.bytes),
            Self::Bytes => {
                let n = Needle::parse(self, input)?;
                if n.mask.iter().any(|m| !m) {
                    return Err(Error::InvalidValue(
                        "les jokers ne sont pas permis à l'écriture".into(),
                    ));
                }
                Ok(n.bytes)
            }
        }
    }

    /// Met en forme des octets lus selon ce type.
    pub fn format(self, bytes: &[u8]) -> String {
        match self {
            Self::Num(t) => Value::from_bytes(t, bytes)
                .map(|v| v.to_string())
                .unwrap_or_else(|_| "?".into()),
            Self::AllInts => "?".into(),
            Self::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Self::Utf16 => {
                let units: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|c| u16::from_le_bytes(*c))
                    .collect();
                String::from_utf16_lossy(&units)
            }
            Self::Bytes => bytes
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

impl fmt::Display for ScanType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Motif d'octets recherché (chaîne ou suite d'octets), avec masque de jokers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Needle {
    pub bytes: Vec<u8>,
    /// `true` = l'octet doit correspondre ; `false` = joker.
    pub mask: Vec<bool>,
}

impl Needle {
    /// Construit selon le type (`Utf8`, `Utf16` ou `Bytes`).
    pub fn parse(ty: ScanType, input: &str) -> Result<Self> {
        let needle = match ty {
            ScanType::Utf8 => Self::exact(input.as_bytes().to_vec()),
            ScanType::Utf16 => {
                Self::exact(input.encode_utf16().flat_map(|u| u.to_le_bytes()).collect())
            }
            ScanType::Bytes => Self::from_hex(input)?,
            _ => {
                return Err(Error::InvalidValue(format!(
                    "le type {ty} n'est pas un motif d'octets"
                )))
            }
        };
        if needle.bytes.is_empty() {
            return Err(Error::InvalidValue("saisie vide".into()));
        }
        Ok(needle)
    }

    fn exact(bytes: Vec<u8>) -> Self {
        let mask = vec![true; bytes.len()];
        Self { bytes, mask }
    }

    /// `48 8B ?? 89` : octets hexadécimaux séparés par des espaces, `?`/`??` = joker.
    pub fn from_hex(s: &str) -> Result<Self> {
        let mut bytes = Vec::new();
        let mut mask = Vec::new();
        for tok in s.split_whitespace() {
            if tok == "?" || tok == "??" {
                bytes.push(0);
                mask.push(false);
                continue;
            }
            let t = tok
                .strip_prefix("0x")
                .or_else(|| tok.strip_prefix("0X"))
                .unwrap_or(tok);
            if t.is_empty() || t.len() > 2 {
                return Err(Error::InvalidValue(format!("octet invalide : « {tok} »")));
            }
            let b = u8::from_str_radix(t, 16)
                .map_err(|_| Error::InvalidValue(format!("octet invalide : « {tok} »")))?;
            bytes.push(b);
            mask.push(true);
        }
        if bytes.is_empty() {
            return Err(Error::InvalidValue("saisie vide".into()));
        }
        Ok(Self { bytes, mask })
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// Vrai si `data` (au moins `len()` octets) correspond au motif.
    pub fn matches(&self, data: &[u8]) -> bool {
        data.len() >= self.bytes.len()
            && self
                .bytes
                .iter()
                .zip(&self.mask)
                .zip(data)
                .all(|((b, m), d)| !m || b == d)
    }
}

/// Tolérance des flottants : intervalle `[bas, haut[` des valeurs qui valent
/// la saisie, comme Cheat Engine.
///
/// Règle : soit `d` le nombre de décimales saisies (chiffres après le point,
/// moins l'exposant éventuel, minimum 0). Une valeur `x` correspond si elle
/// s'arrondit à la saisie à `d` décimales, c'est-à-dire
/// `saisie - 0.5·10^-d <= x < saisie + 0.5·10^-d`.
/// Exemples : `1.5` -> `[1.45, 1.55[` ; `3` -> `[2.5, 3.5[` ; `0.25` -> `[0.245, 0.255[`.
/// Pour `f32`, les bornes sont d'abord arrondies en `f32` (donc `1.55f32` est exclu).
pub fn float_match_range(ty: ValueType, input: &str) -> Result<(f64, f64)> {
    let v = Value::parse(ty, input)?;
    let s = input.trim();
    let (mantissa, exp) = match s.split_once(['e', 'E']) {
        Some((m, e)) => (m, e.parse::<i32>().unwrap_or(0)),
        None => (s, 0),
    };
    let frac = mantissa.split_once('.').map_or(0, |(_, f)| f.len()) as i32;
    let d = (frac - exp).clamp(0, 300);
    let scale = 10f64.powi(d);
    let x = match v {
        Value::F32(f) => f as f64,
        Value::F64(f) => f,
        _ => return Err(Error::InvalidValue("pas un flottant".into())),
    };
    let n = (x * scale).round();
    let (mut lo, mut hi) = (
        (2.0 * n - 1.0) / (2.0 * scale),
        (2.0 * n + 1.0) / (2.0 * scale),
    );
    if ty == ValueType::F32 {
        lo = (lo as f32) as f64;
        hi = (hi as f32) as f64;
    }
    Ok((lo, hi))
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

    #[test]
    fn scan_type_parse_and_format() {
        assert_eq!(
            ScanType::parse("i32").unwrap(),
            ScanType::Num(ValueType::I32)
        );
        assert_eq!(ScanType::parse("UTF16").unwrap(), ScanType::Utf16);
        assert_eq!(ScanType::parse("ints").unwrap(), ScanType::AllInts);
        assert_eq!(ScanType::parse("bytes").unwrap(), ScanType::Bytes);
        assert!(ScanType::parse("zzz").is_err());
        assert_eq!(ScanType::Utf8.format(b"Hero"), "Hero");
        let u16b = ScanType::Utf16.encode("Hi").unwrap();
        assert_eq!(u16b, vec![b'H', 0, b'i', 0]);
        assert_eq!(ScanType::Utf16.format(&u16b), "Hi");
        assert_eq!(ScanType::Bytes.format(&[0x48, 0x8B]), "48 8B");
        assert_eq!(
            ScanType::Num(ValueType::I32).encode("5").unwrap(),
            vec![5, 0, 0, 0]
        );
        assert!(ScanType::Bytes.encode("48 ??").is_err());
    }

    #[test]
    fn needle_wildcards() {
        let n = Needle::parse(ScanType::Bytes, "48 8B ?? 89").unwrap();
        assert_eq!(n.len(), 4);
        assert!(n.matches(&[0x48, 0x8B, 0x00, 0x89]));
        assert!(n.matches(&[0x48, 0x8B, 0xFF, 0x89, 0x12]));
        assert!(!n.matches(&[0x48, 0x8B, 0xFF, 0x88]));
        assert!(!n.matches(&[0x48, 0x8B]));
        assert!(Needle::parse(ScanType::Bytes, "").is_err());
        assert!(Needle::parse(ScanType::Bytes, "GG").is_err());
        assert!(Needle::parse(ScanType::Bytes, "123").is_err());
        assert!(Needle::parse(ScanType::Utf8, "").is_err());
        assert!(Needle::parse(ScanType::AllInts, "1").is_err());
    }

    #[test]
    fn float_tolerance_rule() {
        let (lo, hi) = float_match_range(ValueType::F64, "1.5").unwrap();
        assert!((lo - 1.45).abs() < 1e-12 && (hi - 1.55).abs() < 1e-12);
        let ok = |s: &str, x: f32| {
            let (lo, hi) = float_match_range(ValueType::F32, s).unwrap();
            (x as f64) >= lo && (x as f64) < hi
        };
        assert!(ok("1.5", 1.5));
        assert!(ok("1.5", 1.45)); // borne basse incluse
        assert!(ok("1.5", 1.549));
        assert!(!ok("1.5", 1.55)); // borne haute exclue
        assert!(!ok("1.5", 1.44));
        assert!(ok("3", 2.5));
        assert!(!ok("3", 3.5));
        assert!(ok("0.25", 0.2549));
        assert!(!ok("0.25", 0.26));
        assert!(ok("-1.5", -1.5));
        assert!(!ok("-1.5", -1.56));
        assert!(ok("1e-2", 0.0104));
        assert!(!ok("1.5", f32::NAN));
    }
}
