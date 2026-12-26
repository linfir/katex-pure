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

impl Unit {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "pt" => Unit::Pt,
            "mm" => Unit::Mm,
            "cm" => Unit::Cm,
            "in" => Unit::In,
            "bp" => Unit::Bp,
            "pc" => Unit::Pc,
            "dd" => Unit::Dd,
            "cc" => Unit::Cc,
            "nd" => Unit::Nd,
            "nc" => Unit::Nc,
            "sp" => Unit::Sp,
            "px" => Unit::Px,
            "ex" => Unit::Ex,
            "em" => Unit::Em,
            "mu" => Unit::Mu,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measurement {
    pub number: f64,
    pub unit: Unit,
}
