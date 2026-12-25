//! glue: units, materials and formulas. Every conversion goes through the
//! dimension's SI base unit, so it is deterministic.

pub mod formula;
pub mod material;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Quantity {
    pub value: f64,
    pub unit: String,
}

/// Powers of metre, kilogram, second, kelvin and ampere.
pub type Dim = [f64; 5];
pub const NONE: Dim = [0.0; 5];

pub struct Unit {
    pub name: &'static str,
    pub kind: &'static str,
    pub dim: Dim,
    /// `(value + offset) * factor` is SI.
    pub factor: f64,
    pub offset: f64,
}

const fn u(name: &'static str, kind: &'static str, dim: [i8; 5], factor: f64) -> Unit {
    Unit { name, kind, dim: [dim[0] as f64, dim[1] as f64, dim[2] as f64, dim[3] as f64, dim[4] as f64], factor, offset: 0.0 }
}
const fn degrees(name: &'static str, factor: f64, offset: f64) -> Unit {
    Unit { name, kind: "temperature", dim: [0.0, 0.0, 0.0, 1.0, 0.0], factor, offset }
}

const PI: f64 = std::f64::consts::PI;
const LB: f64 = 0.45359237;
const LBF: f64 = LB * 9.80665;
const FT: f64 = 0.3048;
const INCH: f64 = 0.0254;
const LENGTH: [i8; 5] = [1, 0, 0, 0, 0];
const AREA: [i8; 5] = [2, 0, 0, 0, 0];
const VOLUME: [i8; 5] = [3, 0, 0, 0, 0];
const MASS: [i8; 5] = [0, 1, 0, 0, 0];
const TIME: [i8; 5] = [0, 0, 1, 0, 0];
const SPEED: [i8; 5] = [1, 0, -1, 0, 0];
const RATE: [i8; 5] = [0, 0, -1, 0, 0];
const FORCE: [i8; 5] = [1, 1, -2, 0, 0];
const PRESSURE: [i8; 5] = [-1, 1, -2, 0, 0];
const ENERGY: [i8; 5] = [2, 1, -2, 0, 0];
const POWER: [i8; 5] = [2, 1, -3, 0, 0];
const VOLT: [i8; 5] = [2, 1, -3, 0, -1];
const OHM: [i8; 5] = [2, 1, -3, 0, -2];
const FARAD: [i8; 5] = [-2, -1, 4, 0, 2];
const HENRY: [i8; 5] = [2, 1, -2, 0, -2];
const AMPERE: [i8; 5] = [0, 0, 0, 0, 1];
const PLAIN: [i8; 5] = [0; 5];

/// Exact by definition, or to every digit an f64 has.
pub const UNITS: &[Unit] = &[
    u("mm", "length", LENGTH, 0.001), u("cm", "length", LENGTH, 0.01), u("m", "length", LENGTH, 1.0), u("km", "length", LENGTH, 1000.0),
    u("um", "length", LENGTH, 1e-6), u("nm", "length", LENGTH, 1e-9), u("inch", "length", LENGTH, INCH), u("foot", "length", LENGTH, FT),
    u("ft", "length", LENGTH, FT), u("yard", "length", LENGTH, 0.9144), u("mile", "length", LENGTH, 1609.344), u("mil", "length", LENGTH, INCH / 1000.0),
    u("pt", "length", LENGTH, INCH / 72.0),
    u("mm2", "area", AREA, 1e-6), u("cm2", "area", AREA, 1e-4), u("m2", "area", AREA, 1.0), u("ha", "area", AREA, 1e4), u("acre", "area", AREA, 4046.8564224),
    u("mm3", "volume", VOLUME, 1e-9), u("cm3", "volume", VOLUME, 1e-6), u("m3", "volume", VOLUME, 1.0), u("L", "volume", VOLUME, 1e-3),
    u("mL", "volume", VOLUME, 1e-6), u("gal", "volume", VOLUME, 231.0 * INCH * INCH * INCH),
    u("mg", "mass", MASS, 1e-6), u("g", "mass", MASS, 0.001), u("kg", "mass", MASS, 1.0), u("tonne", "mass", MASS, 1000.0),
    u("oz", "mass", MASS, 0.028349523125), u("lb", "mass", MASS, LB), u("slug", "mass", MASS, LBF / FT),
    u("ms", "time", TIME, 0.001), u("us", "time", TIME, 1e-6), u("ns", "time", TIME, 1e-9), u("s", "time", TIME, 1.0), u("min", "time", TIME, 60.0),
    u("h", "time", TIME, 3600.0), u("day", "time", TIME, 86400.0),
    degrees("K", 1.0, 0.0), degrees("degC", 1.0, 273.15), degrees("degF", 5.0 / 9.0, 459.67),
    u("rad", "angle", PLAIN, 1.0), u("mrad", "angle", PLAIN, 0.001), u("deg", "angle", PLAIN, PI / 180.0), u("rev", "angle", PLAIN, 2.0 * PI),
    u("percent", "ratio", PLAIN, 0.01),
    u("kph", "speed", SPEED, 1.0 / 3.6), u("mph", "speed", SPEED, 0.44704), u("knot", "speed", SPEED, 1852.0 / 3600.0),
    u("Hz", "frequency", RATE, 1.0), u("kHz", "frequency", RATE, 1e3), u("MHz", "frequency", RATE, 1e6), u("GHz", "frequency", RATE, 1e9),
    u("rpm", "rotation", RATE, 2.0 * PI / 60.0),
    u("mN", "force", FORCE, 1e-3), u("N", "force", FORCE, 1.0), u("kN", "force", FORCE, 1e3), u("MN", "force", FORCE, 1e6), u("lbf", "force", FORCE, LBF), u("kgf", "force", FORCE, 9.80665),
    u("Nm", "torque", ENERGY, 1.0), u("Nmm", "torque", ENERGY, 1e-3), u("kNm", "torque", ENERGY, 1e3), u("lbfft", "torque", ENERGY, LBF * FT), u("lbfin", "torque", ENERGY, LBF * INCH),
    u("Pa", "pressure", PRESSURE, 1.0), u("kPa", "pressure", PRESSURE, 1e3), u("MPa", "pressure", PRESSURE, 1e6), u("GPa", "pressure", PRESSURE, 1e9),
    u("bar", "pressure", PRESSURE, 1e5), u("mbar", "pressure", PRESSURE, 100.0), u("atm", "pressure", PRESSURE, 101325.0),
    u("psi", "pressure", PRESSURE, LBF / (INCH * INCH)), u("ksi", "pressure", PRESSURE, 1000.0 * LBF / (INCH * INCH)),
    u("J", "energy", ENERGY, 1.0), u("kJ", "energy", ENERGY, 1e3), u("MJ", "energy", ENERGY, 1e6), u("Wh", "energy", ENERGY, 3600.0), u("kWh", "energy", ENERGY, 3.6e6),
    u("cal", "energy", ENERGY, 4.184), u("kcal", "energy", ENERGY, 4184.0), u("BTU", "energy", ENERGY, 1055.05585262),
    u("mW", "power", POWER, 1e-3), u("W", "power", POWER, 1.0), u("kW", "power", POWER, 1e3), u("MW", "power", POWER, 1e6), u("hp", "power", POWER, 550.0 * LBF * FT),
    u("mV", "voltage", VOLT, 1e-3), u("V", "voltage", VOLT, 1.0), u("kV", "voltage", VOLT, 1e3),
    u("uA", "current", AMPERE, 1e-6), u("mA", "current", AMPERE, 1e-3), u("A", "current", AMPERE, 1.0),
    u("mAh", "charge", [0, 0, 1, 0, 1], 3.6), u("Ah", "charge", [0, 0, 1, 0, 1], 3600.0),
    u("ohm", "resistance", OHM, 1.0), u("kohm", "resistance", OHM, 1e3), u("Mohm", "resistance", OHM, 1e6),
    u("pF", "capacitance", FARAD, 1e-12), u("nF", "capacitance", FARAD, 1e-9), u("uF", "capacitance", FARAD, 1e-6),
    u("uH", "inductance", HENRY, 1e-6), u("mH", "inductance", HENRY, 1e-3), u("H", "inductance", HENRY, 1.0),
    u("cP", "viscosity", [-1, 1, -1, 0, 0], 1e-3), u("cSt", "viscosity", [2, 0, -1, 0, 0], 1e-6),
];

/// A unit by its name. The case counts (mW and MW), except where only one fits.
pub fn unit(name: &str) -> Option<&'static Unit> {
    let name = match name {
        "°C" | "C" | "c" => "degC",
        "°F" | "F" | "f" => "degF",
        "°" => "deg",
        "Ω" => "ohm",
        "%" => "percent",
        "µm" => "um",
        "in" => "inch",
        n => n,
    };
    UNITS.iter().find(|u| u.name == name).or_else(|| {
        let mut like = UNITS.iter().filter(|u| u.name.eq_ignore_ascii_case(name));
        like.next().filter(|_| like.next().is_none())
    })
}

/// Convert a quantity from one unit to another.
///
/// Returns an error for unknown units or incompatible dimensions
/// (e.g. length to mass).
pub fn convert(q: Quantity, to_unit: &str) -> Result<Quantity> {
    if q.unit == to_unit {
        return Ok(q);
    }
    let of = |name: &str| unit(name).with_context(|| format!("unknown unit: {name}"));
    let (from, to) = (of(&q.unit)?, of(to_unit)?);
    anyhow::ensure!(from.dim == to.dim, "incompatible unit conversion: {} ({}) to {to_unit} ({})", q.unit, from.kind, to.kind);
    Ok(Quantity { value: (q.value + from.offset) * from.factor / to.factor - to.offset, unit: to_unit.to_string() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_unit_is_noop() {
        let q = convert(Quantity { value: 10.0, unit: "mm".into() }, "mm").unwrap();
        assert_eq!(q.value, 10.0);
        assert_eq!(q.unit, "mm");
    }

    #[test]
    fn mm_to_m() {
        let q = convert(Quantity { value: 1000.0, unit: "mm".into() }, "m").unwrap();
        assert!((q.value - 1.0).abs() < 1e-9);
        assert_eq!(q.unit, "m");
    }

    #[test]
    fn m_to_mm() {
        let q = convert(Quantity { value: 2.5, unit: "m".into() }, "mm").unwrap();
        assert!((q.value - 2500.0).abs() < 1e-6);
        assert_eq!(q.unit, "mm");
    }

    #[test]
    fn inch_to_cm() {
        let q = convert(Quantity { value: 1.0, unit: "inch".into() }, "cm").unwrap();
        assert!((q.value - 2.54).abs() < 1e-9);
    }

    #[test]
    fn lb_to_kg() {
        let q = convert(Quantity { value: 2.20462, unit: "lb".into() }, "kg").unwrap();
        assert!((q.value - 1.0).abs() < 1e-4);
    }

    #[test]
    fn c_to_f() {
        let q = convert(Quantity { value: 0.0, unit: "c".into() }, "f").unwrap();
        assert!((q.value - 32.0).abs() < 1e-9);
    }

    #[test]
    fn f_to_c() {
        let q = convert(Quantity { value: 32.0, unit: "f".into() }, "c").unwrap();
        assert!((q.value - 0.0).abs() < 1e-9);
    }

    #[test]
    fn c_to_k() {
        let q = convert(Quantity { value: 0.0, unit: "c".into() }, "k").unwrap();
        assert!((q.value - 273.15).abs() < 1e-9);
    }

    #[test]
    fn case_insensitive() {
        let q = convert(Quantity { value: 1.0, unit: "INCH".into() }, "CM").unwrap();
        assert!((q.value - 2.54).abs() < 1e-9);
    }

    #[test]
    fn incompatible_units_error() {
        let res = convert(Quantity { value: 10.0, unit: "m".into() }, "kg");
        assert!(res.is_err());
    }

    #[test]
    fn unknown_unit_error() {
        let res = convert(Quantity { value: 10.0, unit: "xyz".into() }, "m");
        assert!(res.is_err());
    }

    #[test]
    fn unknown_target_unit_error() {
        let res = convert(Quantity { value: 10.0, unit: "m".into() }, "xyz");
        assert!(res.is_err());
    }

    #[test]
    fn engineering_units() {
        let to = |v: f64, a: &str, b: &str| convert(Quantity { value: v, unit: a.into() }, b).unwrap().value;
        for (v, a, b, want) in [
            (180.0, "deg", "rad", PI), (1.0, "MPa", "psi", 145.03773773), (3000.0, "rpm", "Hz", 314.159265359), (1.0, "hp", "W", 745.699871582),
            (100.0, "kph", "mph", 62.137119224), (1.0, "gal", "L", 3.785411784), (1.0, "kWh", "MJ", 3.6), (1.0, "lbfft", "Nm", 1.355817948),
            (1.0, "slug", "kg", 14.593902937), (100.0, "degC", "degF", 212.0), (5.0, "mW", "MW", 5e-9),
        ] {
            assert!((to(v, a, b) / want - 1.0).abs() < 1e-9, "{v} {a} is {} {b}, not {want}", to(v, a, b));
        }
        for (i, u) in UNITS.iter().enumerate() {
            assert!(!UNITS[..i].iter().any(|o| o.name == u.name), "{} is there twice", u.name);
        }
    }
}
