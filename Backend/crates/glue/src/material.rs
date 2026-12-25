//! Materials: typical values at room temperature, to start from. A supplier's
//! data sheet comes first for anything that has to hold.
//!
//! Zero means no source gave a value, and a formula then says so. The first
//! 18 aside, the numbers are from the tables of MechaniCalc, LibreTexts
//! (Roylance, Mechanics of Materials), The Engineering ToolBox, The Wood
//! Database (at 12 % moisture) and Swicofil (fibres); a range gives its middle.

use serde::Serialize;

/// All in SI units.
#[derive(Debug, Clone, Serialize)]
pub struct Material {
    /// The group it is listed in.
    pub kind: &'static str,
    /// How a formula names it: `steel.density`.
    pub id: &'static str,
    pub name: &'static str,
    pub density: f64,
    /// Young's modulus.
    pub stiffness: f64,
    pub poisson: f64,
    /// Where it starts to bend for good (metals), breaks (plastics, and boards
    /// in bending) or is crushed along the grain (wood).
    pub strength: f64,
    /// Heat it lets through, W/(m*K).
    pub conductivity: f64,
    /// Growth per kelvin.
    pub expansion: f64,
    /// J/(kg*K).
    pub heat: f64,
    pub color: [f64; 3],
    pub metal: bool,
    pub roughness: f64,
}

#[allow(clippy::too_many_arguments)]
const fn m(kind: &'static str, id: &'static str, name: &'static str, density: f64, gpa: f64, poisson: f64, mpa: f64, conductivity: f64, um: f64, heat: f64, color: [f64; 3], metal: bool, roughness: f64) -> Material {
    Material { kind, id, name, density, stiffness: gpa * 1e9, poisson, strength: mpa * 1e6, conductivity, expansion: um * 1e-6, heat, color, metal, roughness }
}

pub const MATERIALS: &[Material] = &[
    // Metals
    m("Metals", "steel", "Steel (S235)", 7850.0, 210.0, 0.30, 235.0, 50.0, 12.0, 480.0, [0.42, 0.43, 0.45], true, 0.35),
    m("Metals", "stainless", "Stainless steel (304)", 8000.0, 193.0, 0.29, 215.0, 16.2, 17.2, 500.0, [0.60, 0.60, 0.61], true, 0.25),
    m("Metals", "aluminium", "Aluminium (6061-T6)", 2700.0, 68.9, 0.33, 276.0, 167.0, 23.6, 896.0, [0.80, 0.81, 0.83], true, 0.30),
    m("Metals", "titanium", "Titanium (Ti-6Al-4V)", 4430.0, 113.8, 0.342, 880.0, 6.7, 8.6, 526.0, [0.54, 0.50, 0.46], true, 0.35),
    m("Metals", "copper", "Copper", 8960.0, 117.0, 0.34, 70.0, 390.0, 16.5, 385.0, [0.93, 0.52, 0.33], true, 0.25),
    m("Metals", "brass", "Brass", 8500.0, 100.0, 0.34, 200.0, 115.0, 19.0, 380.0, [0.87, 0.68, 0.28], true, 0.25),
    m("Metals", "cast_iron", "Cast iron (grey)", 7200.0, 110.0, 0.26, 200.0, 50.0, 10.8, 490.0, [0.20, 0.20, 0.21], true, 0.70),
    m("Metals", "steel_a572", "Steel (A572 grade 50)", 7850.0, 207.0, 0.3, 345.0, 54.0, 11.7, 490.0, [0.42, 0.43, 0.45], true, 0.4),
    m("Metals", "steel_4140", "Alloy steel (4140, hot rolled)", 7833.0, 205.0, 0.32, 621.0, 0.0, 11.7, 490.0, [0.36, 0.37, 0.39], true, 0.35),
    m("Metals", "stainless_316", "Stainless steel (316, annealed)", 7998.0, 193.0, 0.26, 207.0, 0.0, 16.0, 490.0, [0.62, 0.62, 0.63], true, 0.22),
    m("Metals", "ductile_iron", "Ductile iron (60-40-18)", 7086.0, 169.0, 0.28, 276.0, 31.0, 10.7, 0.0, [0.24, 0.24, 0.25], true, 0.65),
    m("Metals", "aluminium_5052", "Aluminium (5052-H32)", 2685.0, 70.0, 0.33, 159.0, 0.0, 23.0, 870.0, [0.82, 0.83, 0.84], true, 0.3),
    m("Metals", "aluminium_5083", "Aluminium (5083-H116)", 2657.0, 71.0, 0.33, 214.0, 0.0, 23.0, 870.0, [0.8, 0.81, 0.82], true, 0.32),
    m("Metals", "aluminium_7075", "Aluminium (7075-T6)", 2796.0, 71.0, 0.33, 469.0, 0.0, 23.0, 870.0, [0.76, 0.77, 0.79], true, 0.28),
    m("Metals", "titanium_2", "Titanium (grade 2)", 4511.0, 102.0, 0.34, 276.0, 22.4, 8.8, 523.0, [0.58, 0.55, 0.51], true, 0.35),
    m("Metals", "magnesium", "Magnesium (AZ31)", 1770.0, 45.0, 0.35, 0.0, 100.0, 26.0, 1050.0, [0.72, 0.72, 0.73], true, 0.4),
    m("Metals", "bronze", "Bronze (tin)", 8150.0, 108.0, 0.34, 0.0, 46.0, 17.8, 370.0, [0.66, 0.44, 0.22], true, 0.3),
    m("Metals", "phosphor_bronze", "Phosphor bronze", 8900.0, 116.0, 0.359, 0.0, 0.0, 16.7, 360.0, [0.72, 0.45, 0.27], true, 0.28),
    m("Metals", "nickel", "Nickel", 8908.0, 200.0, 0.31, 0.0, 94.0, 13.0, 461.0, [0.66, 0.61, 0.53], true, 0.25),
    m("Metals", "inconel_625", "Inconel 625", 8442.0, 205.0, 0.28, 379.0, 9.8, 12.0, 0.0, [0.55, 0.54, 0.52], true, 0.35),
    m("Metals", "inconel_718", "Inconel 718 (aged)", 8221.0, 203.0, 0.29, 827.0, 0.0, 12.0, 0.0, [0.52, 0.51, 0.5], true, 0.35),
    m("Metals", "zinc", "Zinc", 7135.0, 108.0, 0.25, 0.0, 116.0, 30.2, 388.0, [0.66, 0.69, 0.72], true, 0.4),
    m("Metals", "tin", "Tin", 7280.0, 47.0, 0.0, 0.0, 68.2, 21.5, 228.0, [0.77, 0.77, 0.74], true, 0.3),
    m("Metals", "lead", "Lead", 11340.0, 13.8, 0.431, 0.0, 35.0, 29.0, 129.0, [0.33, 0.34, 0.37], true, 0.6),
    m("Metals", "tungsten", "Tungsten", 19200.0, 405.0, 0.0, 0.0, 182.0, 4.5, 132.0, [0.38, 0.37, 0.36], true, 0.4),
    m("Metals", "chromium", "Chromium", 7190.0, 279.0, 0.21, 0.0, 94.8, 4.9, 452.0, [0.55, 0.56, 0.56], true, 0.1),
    m("Metals", "molybdenum", "Molybdenum", 10200.0, 329.0, 0.307, 0.0, 139.0, 5.0, 272.0, [0.5, 0.5, 0.52], true, 0.35),
    m("Metals", "silver", "Silver", 10490.0, 83.0, 0.37, 0.0, 429.0, 19.4, 235.0, [0.97, 0.96, 0.91], true, 0.15),
    m("Metals", "gold", "Gold", 19320.0, 74.0, 0.0, 0.0, 315.0, 14.2, 129.0, [1.0, 0.77, 0.34], true, 0.15),
    m("Metals", "platinum", "Platinum", 21400.0, 168.0, 0.38, 0.0, 71.5, 9.0, 133.0, [0.68, 0.64, 0.59], true, 0.2),
    // Wood
    m("Wood", "wood", "Wood (spruce, along the grain)", 450.0, 11.0, 0.35, 24.0, 0.12, 4.0, 1600.0, [0.62, 0.42, 0.22], false, 0.75),
    m("Wood", "balsa", "Balsa", 150.0, 3.71, 0.0, 11.6, 0.048, 0.0, 0.0, [0.86, 0.75, 0.58], false, 0.85),
    m("Wood", "cedar", "Western red cedar", 370.0, 7.66, 0.0, 31.4, 0.0, 0.0, 0.0, [0.55, 0.3, 0.18], false, 0.75),
    m("Wood", "pine", "Pine (Scots)", 550.0, 10.08, 0.0, 41.5, 0.12, 0.0, 1500.0, [0.76, 0.57, 0.34], false, 0.7),
    m("Wood", "douglas_fir", "Douglas fir", 510.0, 12.17, 0.0, 47.9, 0.12, 0.0, 0.0, [0.7, 0.45, 0.26], false, 0.7),
    m("Wood", "oak", "Oak (English)", 675.0, 10.6, 0.0, 46.3, 0.17, 0.0, 1700.0, [0.55, 0.38, 0.2], false, 0.65),
    m("Wood", "oak_red", "Oak (red)", 700.0, 12.14, 0.0, 46.8, 0.17, 0.0, 1700.0, [0.62, 0.4, 0.26], false, 0.65),
    m("Wood", "beech", "Beech", 710.0, 14.31, 0.0, 57.0, 0.14, 0.0, 0.0, [0.76, 0.56, 0.4], false, 0.6),
    m("Wood", "birch", "Birch (yellow)", 690.0, 13.86, 0.0, 56.3, 0.14, 0.0, 0.0, [0.8, 0.65, 0.46], false, 0.6),
    m("Wood", "maple", "Maple (hard)", 705.0, 12.62, 0.0, 54.0, 0.16, 0.0, 0.0, [0.83, 0.69, 0.5], false, 0.55),
    m("Wood", "ash", "Ash (European)", 680.0, 12.31, 0.0, 51.0, 0.16, 0.0, 0.0, [0.79, 0.67, 0.49], false, 0.65),
    m("Wood", "walnut", "Walnut (black)", 610.0, 11.59, 0.0, 52.3, 0.15, 0.0, 0.0, [0.25, 0.15, 0.09], false, 0.55),
    m("Wood", "teak", "Teak", 655.0, 12.28, 0.0, 54.8, 0.0, 0.0, 0.0, [0.5, 0.32, 0.15], false, 0.55),
    m("Wood", "mahogany", "Mahogany (Honduran)", 590.0, 10.06, 0.0, 46.6, 0.0, 0.0, 0.0, [0.42, 0.18, 0.1], false, 0.5),
    m("Wood", "plywood", "Plywood", 500.0, 7.8, 0.0, 38.0, 0.13, 0.0, 0.0, [0.72, 0.55, 0.35], false, 0.75),
    m("Wood", "mdf", "MDF board", 800.0, 3.6, 0.0, 36.0, 0.0, 0.0, 0.0, [0.55, 0.42, 0.28], false, 0.85),
    // Stone, glass and ceramics
    m("Stone, glass and ceramics", "concrete", "Concrete (C30)", 2400.0, 33.0, 0.20, 30.0, 1.7, 10.0, 900.0, [0.50, 0.50, 0.47], false, 0.95),
    m("Stone, glass and ceramics", "glass", "Glass", 2500.0, 70.0, 0.22, 45.0, 1.0, 9.0, 840.0, [0.78, 0.88, 0.86], false, 0.05),
    m("Stone, glass and ceramics", "brick", "Brickwork", 1700.0, 0.0, 0.0, 0.0, 0.77, 5.0, 900.0, [0.52, 0.2, 0.13], false, 0.95),
    m("Stone, glass and ceramics", "aerated_concrete", "Aerated concrete", 500.0, 0.0, 0.0, 0.0, 0.16, 0.0, 0.0, [0.72, 0.72, 0.7], false, 0.95),
    m("Stone, glass and ceramics", "granite", "Granite", 2600.0, 66.0, 0.25, 0.0, 2.8, 6.5, 790.0, [0.38, 0.36, 0.36], false, 0.45),
    m("Stone, glass and ceramics", "marble", "Marble", 2700.0, 0.0, 0.25, 0.0, 2.5, 0.0, 880.0, [0.88, 0.87, 0.85], false, 0.2),
    m("Stone, glass and ceramics", "limestone", "Limestone", 2750.0, 0.0, 0.25, 0.0, 1.3, 8.0, 910.0, [0.74, 0.69, 0.57], false, 0.85),
    m("Stone, glass and ceramics", "sandstone", "Sandstone", 2250.0, 0.0, 0.0, 0.0, 1.7, 11.6, 920.0, [0.7, 0.53, 0.34], false, 0.95),
    m("Stone, glass and ceramics", "plasterboard", "Plasterboard", 800.0, 0.0, 0.0, 0.0, 0.17, 0.0, 1090.0, [0.85, 0.84, 0.81], false, 0.9),
    m("Stone, glass and ceramics", "asphalt", "Asphalt", 2360.0, 0.0, 0.0, 0.0, 0.75, 0.0, 920.0, [0.05, 0.05, 0.055], false, 0.95),
    m("Stone, glass and ceramics", "sand", "Sand (dry)", 1500.0, 0.0, 0.0, 0.0, 0.2, 0.0, 800.0, [0.76, 0.64, 0.44], false, 1.0),
    m("Stone, glass and ceramics", "soil", "Soil (moist)", 2050.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1480.0, [0.2, 0.13, 0.08], false, 1.0),
    m("Stone, glass and ceramics", "ice", "Ice (0 °C)", 917.0, 9.1, 0.33, 0.0, 2.18, 51.0, 2090.0, [0.78, 0.9, 0.96], false, 0.08),
    m("Stone, glass and ceramics", "borosilicate", "Glass (borosilicate)", 2210.0, 0.0, 0.0, 0.0, 1.005, 4.0, 750.0, [0.86, 0.92, 0.9], false, 0.05),
    m("Stone, glass and ceramics", "fused_silica", "Fused silica", 2200.0, 0.0, 0.0, 0.0, 0.0, 0.55, 700.0, [0.92, 0.95, 0.96], false, 0.03),
    m("Stone, glass and ceramics", "alumina", "Alumina", 3900.0, 390.0, 0.26, 0.0, 30.0, 8.1, 718.0, [0.92, 0.91, 0.86], false, 0.4),
    m("Stone, glass and ceramics", "silicon_carbide", "Silicon carbide", 3160.0, 450.0, 0.15, 0.0, 120.0, 4.2, 670.0, [0.12, 0.13, 0.14], false, 0.4),
    m("Stone, glass and ceramics", "silicon", "Silicon", 2330.0, 150.0, 0.24, 0.0, 149.0, 2.6, 750.0, [0.25, 0.27, 0.31], false, 0.15),
    // Plastics and rubber
    m("Plastics and rubber", "pla", "PLA (3D print)", 1240.0, 3.5, 0.36, 50.0, 0.13, 68.0, 1800.0, [0.90, 0.45, 0.10], false, 0.45),
    m("Plastics and rubber", "petg", "PETG (3D print)", 1270.0, 2.1, 0.38, 47.0, 0.20, 60.0, 1200.0, [0.20, 0.45, 0.70], false, 0.35),
    m("Plastics and rubber", "abs", "ABS", 1050.0, 2.2, 0.37, 40.0, 0.17, 90.0, 1400.0, [0.10, 0.10, 0.11], false, 0.50),
    m("Plastics and rubber", "nylon", "Nylon (PA6)", 1140.0, 2.7, 0.39, 70.0, 0.25, 80.0, 1700.0, [0.88, 0.87, 0.80], false, 0.50),
    m("Plastics and rubber", "rubber", "Rubber", 1100.0, 0.01, 0.49, 15.0, 0.16, 160.0, 1900.0, [0.03, 0.03, 0.03], false, 0.85),
    m("Plastics and rubber", "polycarbonate", "Polycarbonate (PC)", 1200.0, 2.6, 0.42, 70.0, 0.19, 67.0, 1200.0, [0.8, 0.86, 0.9], false, 0.1),
    m("Plastics and rubber", "acrylic", "Acrylic (PMMA)", 1190.0, 3.2, 0.0, 0.0, 0.19, 71.0, 1500.0, [0.88, 0.93, 0.95], false, 0.05),
    m("Plastics and rubber", "asa", "ASA", 1060.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.78, 0.78, 0.75], false, 0.5),
    m("Plastics and rubber", "hips", "High-impact polystyrene (HIPS)", 1040.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.9, 0.9, 0.88], false, 0.5),
    m("Plastics and rubber", "nylon_12", "Nylon (PA12)", 1010.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.8, 0.8, 0.78], false, 0.7),
    m("Plastics and rubber", "pvc", "PVC (rigid)", 1400.0, 2.4, 0.42, 53.0, 0.19, 75.0, 1000.0, [0.6, 0.62, 0.64], false, 0.4),
    m("Plastics and rubber", "hdpe", "Polyethylene (HDPE)", 950.0, 0.8, 0.42, 25.0, 0.46, 150.0, 2100.0, [0.9, 0.91, 0.9], false, 0.45),
    m("Plastics and rubber", "ldpe", "Polyethylene (LDPE)", 910.0, 0.28, 0.0, 0.0, 0.33, 150.0, 2100.0, [0.88, 0.89, 0.9], false, 0.4),
    m("Plastics and rubber", "polypropylene", "Polypropylene (PP)", 910.0, 1.5, 0.42, 35.0, 0.16, 81.0, 1920.0, [0.86, 0.87, 0.86], false, 0.45),
    m("Plastics and rubber", "polystyrene", "Polystyrene (solid)", 1040.0, 3.2, 0.34, 0.0, 0.0, 70.0, 1300.0, [0.92, 0.92, 0.9], false, 0.3),
    m("Plastics and rubber", "pet", "PET", 1350.0, 2.4, 0.0, 55.0, 0.0, 59.4, 1250.0, [0.8, 0.88, 0.88], false, 0.1),
    m("Plastics and rubber", "acetal", "Acetal (POM)", 1420.0, 2.8, 0.0, 0.0, 0.23, 95.0, 1460.0, [0.93, 0.93, 0.91], false, 0.35),
    m("Plastics and rubber", "ptfe", "PTFE", 2290.0, 0.4, 0.0, 0.0, 0.25, 120.0, 1172.0, [0.95, 0.95, 0.94], false, 0.4),
    m("Plastics and rubber", "epoxy", "Epoxy resin", 1200.0, 3.5, 0.25, 45.0, 0.35, 60.0, 1000.0, [0.78, 0.65, 0.35], false, 0.15),
    m("Plastics and rubber", "polyurethane", "Polyurethane rubber", 1200.0, 0.025, 0.0, 30.0, 0.0, 125.0, 0.0, [0.85, 0.6, 0.2], false, 0.6),
    // Composites
    m("Composites", "carbon_fibre", "Carbon fibre (woven, in its plane)", 1600.0, 70.0, 0.10, 600.0, 5.0, 2.0, 1000.0, [0.05, 0.05, 0.06], false, 0.30),
    m("Composites", "glass_fibre", "Glass fibre in epoxy", 1800.0, 26.0, 0.28, 530.0, 0.0, 19.0, 0.0, [0.62, 0.66, 0.5], false, 0.4),
    // Insulation and soft materials
    m("Insulation and soft materials", "cork", "Cork", 180.0, 0.032, 0.25, 1.4, 0.043, 180.0, 1900.0, [0.6, 0.42, 0.26], false, 0.95),
    m("Insulation and soft materials", "mineral_wool", "Mineral wool", 100.0, 0.0, 0.0, 0.0, 0.04, 0.0, 0.0, [0.55, 0.5, 0.32], false, 1.0),
    m("Insulation and soft materials", "glass_wool", "Glass wool", 64.0, 0.0, 0.0, 0.0, 0.042, 0.0, 840.0, [0.88, 0.78, 0.35], false, 1.0),
    m("Insulation and soft materials", "eps", "Polystyrene foam (EPS)", 20.0, 0.0, 0.0, 0.0, 0.035, 0.0, 1300.0, [0.95, 0.95, 0.95], false, 0.9),
    m("Insulation and soft materials", "paper", "Paper", 900.0, 0.0, 0.0, 0.0, 0.05, 0.0, 1340.0, [0.93, 0.92, 0.88], false, 0.95),
    // Fibres
    m("Fibres", "cotton", "Cotton fibre", 1520.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1400.0, [0.92, 0.9, 0.84], false, 1.0),
    m("Fibres", "wool", "Wool fibre", 1310.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.85, 0.79, 0.68], false, 1.0),
    m("Fibres", "silk", "Silk (raw)", 1340.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.93, 0.88, 0.76], false, 0.4),
    m("Fibres", "linen", "Linen (flax)", 1485.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.78, 0.7, 0.55], false, 1.0),
    m("Fibres", "viscose", "Viscose", 1520.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.88, 0.86, 0.84], false, 0.6),
    m("Fibres", "polyester", "Polyester fibre", 1380.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1250.0, [0.86, 0.87, 0.9], false, 0.6),
    m("Fibres", "acrylic_fibre", "Acrylic fibre", 1180.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.86, 0.84, 0.8], false, 0.9),
    m("Fibres", "aramid", "Aramid fibre", 1440.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, [0.87, 0.74, 0.25], false, 0.6),
    // Liquids
    m("Liquids", "water", "Water (20 °C)", 998.2, 0.0, 0.0, 0.0, 0.598, 0.0, 4182.0, [0.20, 0.45, 0.60], false, 0.05),
    m("Liquids", "sea_water", "Sea water", 1025.0, 0.0, 0.0, 0.0, 0.0, 0.0, 3930.0, [0.08, 0.32, 0.42], false, 0.05),
    m("Liquids", "ethanol", "Ethanol (20 °C)", 790.0, 0.0, 0.0, 0.0, 0.17, 0.0, 2430.0, [0.88, 0.93, 0.95], false, 0.05),
    m("Liquids", "petrol", "Petrol", 737.0, 0.0, 0.0, 0.0, 0.13, 0.0, 2220.0, [0.9, 0.8, 0.4], false, 0.05),
    m("Liquids", "diesel", "Diesel", 850.0, 0.0, 0.0, 0.0, 0.13, 0.0, 2050.0, [0.8, 0.65, 0.25], false, 0.05),
    m("Liquids", "engine_oil", "Engine oil", 900.0, 0.0, 0.0, 0.0, 0.145, 0.0, 2090.0, [0.45, 0.27, 0.06], false, 0.05),
    m("Liquids", "glycerine", "Glycerine", 1261.0, 0.0, 0.0, 0.0, 0.285, 0.0, 2430.0, [0.92, 0.93, 0.92], false, 0.05),
    m("Liquids", "milk", "Milk", 1035.0, 0.0, 0.0, 0.0, 0.53, 0.0, 3930.0, [0.95, 0.94, 0.9], false, 0.2),
    m("Liquids", "mercury", "Mercury", 13590.0, 0.0, 0.0, 0.0, 8.4, 0.0, 140.0, [0.7, 0.71, 0.73], true, 0.03),
    // Gases
    m("Gases", "air", "Air (20 °C)", 1.204, 0.0, 0.0, 0.0, 0.0257, 0.0, 1005.0, [0.90, 0.95, 1.00], false, 0.05),
    m("Gases", "hydrogen", "Hydrogen (0 °C)", 0.0899, 0.0, 0.0, 0.0, 0.168, 0.0, 0.0, [0.92, 0.94, 1.0], false, 0.05),
    m("Gases", "helium", "Helium (20 °C)", 0.1664, 0.0, 0.0, 0.0, 0.142, 0.0, 0.0, [1.0, 0.92, 0.85], false, 0.05),
    m("Gases", "nitrogen", "Nitrogen (20 °C)", 1.165, 0.0, 0.0, 0.0, 0.024, 0.0, 0.0, [0.85, 0.9, 1.0], false, 0.05),
    m("Gases", "oxygen", "Oxygen (20 °C)", 1.331, 0.0, 0.0, 0.0, 0.024, 0.0, 0.0, [0.8, 0.9, 1.0], false, 0.05),
    m("Gases", "carbon_dioxide", "Carbon dioxide (20 °C)", 1.842, 0.0, 0.0, 0.0, 0.0146, 0.0, 0.0, [0.85, 0.85, 0.85], false, 0.05),
    m("Gases", "methane", "Methane (20 °C)", 0.668, 0.0, 0.0, 0.0, 0.03, 0.0, 0.0, [0.8, 0.88, 1.0], false, 0.05),
    m("Gases", "argon", "Argon (20 °C)", 1.661, 0.0, 0.0, 0.0, 0.016, 0.0, 0.0, [0.85, 0.8, 1.0], false, 0.05),
];

pub fn material(id: &str) -> Option<&'static Material> {
    MATERIALS.iter().find(|m| m.id == id)
}

impl Material {
    /// A property a formula can use, in SI, with its powers of the base units.
    pub fn property(&self, name: &str) -> Option<(f64, crate::Dim)> {
        let (value, dim) = match name {
            "density" => (self.density, [-3.0, 1.0, 0.0, 0.0, 0.0]),
            "stiffness" => (self.stiffness, [-1.0, 1.0, -2.0, 0.0, 0.0]),
            "poisson" => (self.poisson, crate::NONE),
            "strength" => (self.strength, [-1.0, 1.0, -2.0, 0.0, 0.0]),
            "conductivity" => (self.conductivity, [1.0, 1.0, -3.0, -1.0, 0.0]),
            "expansion" => (self.expansion, [0.0, 0.0, 0.0, -1.0, 0.0]),
            "heat" => (self.heat, [2.0, 0.0, -2.0, -1.0, 0.0]),
            _ => return None,
        };
        // Water has no stiffness: 0 would be a wrong number, not a missing one.
        (value != 0.0).then_some((value, dim))
    }

    /// For CalculiX, in the units its models in mm need: N, mm, s, tonne. A
    /// density in kg/m³ there is the usual mistake, a trillion times too heavy.
    pub fn calculix(&self) -> Option<String> {
        if self.stiffness == 0.0 || self.poisson == 0.0 {
            return None;
        }
        let mut out = format!(
            "** {}: typical values, for a model in mm (N, mm, s, tonne, MPa)\n*MATERIAL, NAME={}\n*ELASTIC\n{}, {}\n*DENSITY\n{:e}\n",
            self.name, self.id.to_uppercase(), self.stiffness / 1e6, self.poisson, self.density / 1e12
        );
        for (card, value) in [("EXPANSION", format!("{:e}", self.expansion)), ("CONDUCTIVITY", self.conductivity.to_string()), ("SPECIFIC HEAT", format!("{:e}", self.heat * 1e6))] {
            if !value.starts_with("0e") && value != "0" {
                out += &format!("*{card}\n{value}\n");
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steel_for_calculix() {
        let text = material("steel").unwrap().calculix().unwrap();
        assert!(text.contains("\n210000, 0.3\n*DENSITY\n7.85e-9\n"), "{text}");
        assert!(material("water").unwrap().calculix().is_none() && material("water").unwrap().property("stiffness").is_none());
    }

    #[test]
    fn the_table_makes_sense() {
        let mut ids = std::collections::HashSet::new();
        for m in MATERIALS {
            assert!(ids.insert(m.id) && m.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'), "{}", m.id);
            assert!(m.density > 0.05 && m.density < 23_000.0 && m.stiffness < 1e12 && (0.0..0.5).contains(&m.poisson), "{}", m.id);
            assert!(m.strength < 1.0e9 && m.conductivity < 500.0 && m.expansion < 3e-4 && m.heat < 5000.0, "{}", m.id);
        }
        // Left out where nothing is known, instead of a zero a solver would take.
        assert!(!material("steel_4140").unwrap().calculix().unwrap().contains("CONDUCTIVITY"));
        assert!(material("oak").unwrap().calculix().is_none());
    }
}
