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
