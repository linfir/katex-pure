/// Units of TeX lengths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Pt,
    Mm,
    Cm,
    In,
    Bp,
    Pc,
    Dd,
    Cc,
    Nd,
    Nc,
    Sp,
    Px,
    Ex,
    Em,
    Mu,
}

/// In the order of the enum.
const NAMES: [(&str, Unit); 15] = [
    ("pt", Unit::Pt),
    ("mm", Unit::Mm),
    ("cm", Unit::Cm),
    ("in", Unit::In),
    ("bp", Unit::Bp),
    ("pc", Unit::Pc),
    ("dd", Unit::Dd),
    ("cc", Unit::Cc),
    ("nd", Unit::Nd),
    ("nc", Unit::Nc),
    ("sp", Unit::Sp),
    ("px", Unit::Px),
    ("ex", Unit::Ex),
    ("em", Unit::Em),
    ("mu", Unit::Mu),
];

impl Unit {
    pub fn from_name(name: &str) -> Option<Self> {
        NAMES.iter().find(|row| row.0 == name).map(|row| row.1)
    }

    pub fn name(self) -> &'static str {
        NAMES[self as usize].0
    }

    /// Length in TeX points, if it does not depend on the font.
    pub fn points(self) -> Option<f64> {
        Some(match self {
            Unit::Pt => 1.0,
            Unit::Mm => 7227.0 / 2540.0,
            Unit::Cm => 7227.0 / 254.0,
            Unit::In => 72.27,
            Unit::Bp | Unit::Px => 803.0 / 800.0,
            Unit::Pc => 12.0,
            Unit::Dd => 1238.0 / 1157.0,
            Unit::Cc => 14856.0 / 1157.0,
            Unit::Nd => 685.0 / 642.0,
            Unit::Nc => 1370.0 / 107.0,
            Unit::Sp => 1.0 / 65536.0,
            Unit::Ex | Unit::Em | Unit::Mu => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurement {
    pub number: f64,
    pub unit: Unit,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_in_order() {
        for (i, (name, unit)) in NAMES.into_iter().enumerate() {
            assert_eq!(unit as usize, i);
            assert_eq!(unit.name(), name);
        }
    }
}
