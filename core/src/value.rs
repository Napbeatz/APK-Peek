//! Typed resource values (Res_value) shared by binary XML and resources.arsc.

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Ref(u32),
    Attr(u32),
    Str(String),
    Float(f32),
    /// Dimension in dp (other units are converted roughly).
    Dimen(f32),
    /// Fraction as 0..1 (base) value.
    Fraction(f32),
    Int(i64),
    Bool(bool),
    Color(u32),
}

impl Value {
    pub fn from_typed(t: u8, d: u32) -> Value {
        match t {
            0x00 => Value::Null,
            0x01 | 0x07 => Value::Ref(d),
            0x02 | 0x08 => Value::Attr(d),
            0x04 => Value::Float(f32::from_bits(d)),
            0x05 => Value::Dimen(complex(d) * unit_scale(d & 0xf)),
            0x06 => Value::Fraction(complex(d)),
            0x10 => Value::Int(d as i32 as i64),
            0x11 => Value::Int(d as i64),
            0x12 => Value::Bool(d != 0),
            0x1c => Value::Color(d),
            0x1d => Value::Color(0xff00_0000 | d),
            0x1e => Value::Color(expand4(d)),
            0x1f => Value::Color(0xff00_0000 | expand4(d)),
            _ => Value::Int(d as i64),
        }
    }

    pub fn as_f32(&self) -> Option<f32> {
        match self {
            Value::Float(f) | Value::Dimen(f) | Value::Fraction(f) => Some(*f),
            Value::Int(i) => Some(*i as f32),
            Value::Str(s) => s.trim().trim_end_matches("dp").trim_end_matches("dip").trim_end_matches("px").trim_end_matches('%').parse().ok(),
            _ => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Value::Int(i) => Some(*i),
            Value::Float(f) => Some(*f as i64),
            Value::Str(s) => s.trim().parse().ok(),
            Value::Bool(b) => Some(*b as i64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
}

fn complex(d: u32) -> f32 {
    const RADIX: [f32; 4] = [1.0 / (1u32 << 0) as f32, 1.0 / (1u32 << 7) as f32, 1.0 / (1u32 << 15) as f32, 1.0 / (1u32 << 23) as f32];
    let mantissa = (d & 0xffff_ff00) as i32 >> 8;
    mantissa as f32 * RADIX[((d >> 4) & 3) as usize]
}

fn unit_scale(unit: u32) -> f32 {
    match unit {
        0 => 1.0,          // px (treated as dp)
        1 | 2 => 1.0,      // dip, sp
        3 => 160.0 / 72.0, // pt
        4 => 160.0,        // in
        5 => 160.0 / 25.4, // mm
        _ => 1.0,
    }
}

fn expand4(d: u32) -> u32 {
    let mut out = 0;
    for i in 0..4 {
        let n = (d >> (i * 4)) & 0xf;
        out |= (n * 17) << (i * 8);
    }
    out
}
