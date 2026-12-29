use super::*;

#[test]
fn formulas_of_an_app() {
    let own = |name: &str, text: Option<&str>, value: f64, unit: &str| Own { name: name.into(), text: text.map(Into::into), value, unit: unit.into() };
    let (text, plain) = from_app(&[
        own("reach", Some("arm * 2 + 3 mm"), 1.003, "m"), // before the line it needs
        own("arm", Some("500 mm"), 0.5, "m"),
        own("lift", Some("sin(30) * arm"), 0.25, "m"),    // degrees in the app
        own("half", Some("lift / 2"), 0.125, "m"),
        own("odd", Some("vlookup(arm)"), 7.0, ""),
        own("bad name", None, 1.0, ""),
        own("trick", Some("1\nhidden = 2"), 3.0, ""),
        own("pi", None, 3.0, ""),
        own("rate", None, 5.0, "1/s^1"),
    ], 0.0);
    assert_eq!((text.as_str(), plain), ("reach = arm * 2 + 3 mm\narm = 500 mm\nlift = 0.25 m\nhalf = lift / 2\nodd = 7\ntrick = 3\nrate = 5 / 1 s^1\n", 3));
    assert!(work(&text, 0.0).iter().all(|r| r.error.is_none()));
    // One needs the other: numbers.
    assert_eq!(from_app(&[own("a", Some("b"), 1.0, ""), own("b", Some("a"), 1.0, "")], 0.0), ("a = 1\nb = 1\n".into(), 2));
}

const ARM: &str = "reach = arm_length * cos(angle) in mm  # needs the lines below\narm_length = 500 mm\nangle = 60 deg\nweight = 2 L * steel.density\nswing = angle * sin(t * 2)\n";

fn row(text: &str, name: &str) -> Row {
    work(text, 0.0).into_iter().find(|r| r.name == name).unwrap()
}
fn show(text: &str) -> String {
    let r = work(text, 0.0).pop().unwrap();
    r.error.unwrap_or_else(|| format!("{} {}", short(r.value), r.unit).trim_end().to_string())
}

#[test]
fn works_out_a_sheet() {
    let r = row(ARM, "reach");
    assert!((r.value - 250.0).abs() < 1e-9 && r.unit == "mm" && (r.si - 0.25).abs() < 1e-12 && r.length && !r.input, "{r:?}");
    assert!(row(ARM, "arm_length").input && row(ARM, "angle").angle);
    assert_eq!((short(row(ARM, "weight").value), row(ARM, "weight").unit.as_str()), (15.7, "kg"));
    assert!(row(ARM, "swing").moves && row(ARM, "swing").angle && work(ARM, 0.5)[4].si > 0.8);
}

#[test]
fn units_go_through_the_sum() {
    for (text, want) in [
        ("a = 5 inch in mm", "127 mm"), ("a = 3000 rpm in rad/s", "314.1593 rad/s"), ("a = 3000 rpm / (1 rev) in Hz", "50 Hz"), ("a = 7850 kg/m^3 * 1 L in kg", "7.85 kg"),
        ("a = 20 degC in degF", "68 degF"), ("a = 100 N / (2 cm * 5 mm)", "1 MPa"), ("a = sqrt(9 m2)", "3 m"), ("a = -2^2", "-4"), ("a = 2^3^2", "512"),
        ("a = 1 + 2 * 3 - 4 / 2", "5"), ("a = atan2(1 m, 1 m)", "45 deg"), ("a = 50 W/(m*K) * 1 m", "50 m^2*kg/s^3/K"), ("g = 3 m\na = 2 * g", "6 m"),
        ("a = 12 V / 4 ohm", "3 A"), ("a = 10 Nm * 100 rpm in W", "104.7198 W"), ("a = 1.5e-3 m", "0.0015 m"),
    ] {
        assert_eq!(show(text), want, "{text}");
    }
}

#[test]
fn says_what_is_wrong() {
    for (text, want) in [
        ("a = 2 m + 3 kg", "mass can't be added to length"), ("a = b * 2", "b isn't there"), ("a = a + 1", "a needs itself"), ("a = 1 / 0", "no answer"),
        ("a = 5 blobs", "blobs isn't a unit"), ("a = (1 + 2", "a closing bracket is missing"), ("a = sin(2 m)", "takes a plain number"), ("hello", "name = formula"),
        ("a = 2 m in kg", "can't be shown in kg"), ("a = 2 *", "missing at the end"), ("a = 1\na = 2", "there twice"), ("a = 2 $ 3", "$ can't be used"),
    ] {
        let e = work(text, 0.0).pop().unwrap().error.unwrap_or_default();
        assert!(e.contains(want), "{text}: {e}");
    }
    // Long and tangled sheets end with a word, not with the app.
    assert!(work(&format!("a = 1{}", "+1".repeat(50_000)), 0.0)[0].error.as_deref().unwrap().contains("too long"));
    assert!(work(&format!("a = 1 m{}", "*(m".repeat(50_000)), 0.0)[0].error.is_some());
    let sums: String = (0..90).map(|i| format!("a{i} = a{}{}\n", i + 1, "+1".repeat(190))).collect();
    assert!(work(&format!("{sums}a90 = 1"), 0.0)[0].error.is_some());
    let doubling: String = (1..90).map(|i| format!("a{i} = a{0} + a{0}\n", i - 1)).collect();
    assert!(work(&format!("a0 = 1 deg\n{doubling}"), 0.0)[89].angle);
    let many = work(&"a = 1\n".repeat(600), 0.0);
    assert!(many.len() == 501 && many[500].error.as_deref().unwrap().contains("500 lines"));
    let deep = format!("a = {}1{}", "(".repeat(5000), ")".repeat(5000));
    assert!(work(&deep, 0.0)[0].error.is_some());
    let chain: String = (0..400).map(|i| format!("a{i} = a{} + 1\n", i + 1)).collect();
    assert!(work(&chain, 0.0)[0].error.is_some());
}

#[test]
fn takes_back_what_another_app_changed() {
    let new = HashMap::from([("arm_length".to_string(), 0.75), ("angle".into(), 30f64.to_radians()), ("reach".into(), 9.0)]);
    let text = with_inputs(ARM, &new).unwrap();
    assert!(text.contains("arm_length = 750 mm\nangle = 30 deg\n") && text.contains("reach = arm_length * cos(angle) in mm  # needs"), "{text}");
    assert!(with_inputs(&text, &new).is_none());
    assert_eq!(with_inputs("a = 20 degC in K # x", &HashMap::from([("a".into(), 303.15)])).unwrap(), "a = 30 degC in K # x");
}

#[test]
fn takes_formulas_from_code() {
    let robot = "import math\nARM_LENGTH = 2.0      # metres\nbase = box('x', (1, 1))\ndef update(t):\n    speed = control(\"Speed\", 2.0, 0.0, 6.0)\n    arm.rotation_euler.y = math.radians(60) * math.sin(t * speed)\n";
    assert_eq!(from_code(robot, "py"), "ARM_LENGTH = 2\nspeed = 2\narm_rotation_euler_y = 60 deg * sin(t * speed)\n");
    assert_eq!(from_code("l = 3; % long\nh = l * sin(pi/6);\nif l == 3\ndisp(h)", "m"), "l = 3\nh = l * sin(pi / 6)\n");
    let scad = from_code("a = 30;\nh = 10 * sin(a); // high\ncube(h);", "scad");
    assert!((row(&scad, "h").si - 5.0).abs() < 1e-9, "{scad}");
}

#[test]
fn writes_every_language() {
    let has = |lang: Lang, want: &str| {
        let text = write(ARM, 0.0, lang).unwrap();
        assert!(text.contains(want), "{lang:?}: {want}\n{text}");
    };
    has(Lang::Python, "arm_length = 0.5\n");
    has(Lang::Python, "reach = arm_length * math.cos(angle)\n");
    has(Lang::Octave, "weight = 0.002 * 7850.0;\n");
    has(Lang::OpenScad, "reach = arm_length * cos((angle) * 180 / PI);\n");
    has(Lang::Tcl, "set reach [expr {$arm_length * cos($angle)}]\n");
    has(Lang::Lammps, "variable reach equal v_arm_length*cos(v_angle)\n");
    assert!(write("a = max(2, 3)", 0.0, Lang::Lammps).unwrap().contains("equal (((2.0)+(3.0)+sqrt(((2.0)-(3.0))^2))/2)"));
    has(Lang::Rust, "pub fn reach(t: f64) -> f64 { arm_length(t) * (angle(t)).cos() }\n");
    has(Lang::Rust, "pub fn arm_length(_t: f64) -> f64 { 0.5 }\n");
    has(Lang::SolidWorks, "\"reach\"= 250.0mm\n");
    has(Lang::SolidWorks, "\"angle\"= 60.0deg\n");
    has(Lang::Fusion, "reach,mm,250 mm,\n");
    has(Lang::Lisp, "(setq reach 250.0");
    has(Lang::Table, "reach,250,mm,0.25");
    // Steel for a model in mm: the number solvers want and people get wrong.
    assert!(write("rho = steel.density", 0.0, Lang::CalculiX).unwrap().contains("** rho = 7.85"));
    assert!(write("a = 1 +", 0.0, Lang::Python).unwrap_err().starts_with("line 1: "));
    assert!(write("if = 3\nb = if", 0.0, Lang::Python).unwrap().contains("if_ = 3.0\nb = if_\n"));
}

#[test]
fn live_apps_work_it_out_themselves() {
    let rows = live(ARM, 0.0, Lang::Driver).unwrap();
    let of = |n: &str| rows.iter().find(|r| r.name == n).unwrap();
    assert_eq!(of("swing").formula.as_deref(), Some("angle * sin((frame / fps) * 2.0)"));
    assert!(of("angle").formula.is_none() && of("angle").angle);
    // Each one after what it needs.
    assert!(rows.iter().position(|r| r.name == "angle") < rows.iter().position(|r| r.name == "reach"));
    let rows = live("m = 2 kg\nw = m * g0\nl = 2 m * sin(30 deg)", 0.0, Lang::FreeCad).unwrap();
    assert_eq!((rows[0].alias.as_str(), rows[1].formula.as_deref()), ("m_", Some("m_ * (9.80665 m/s^2)")));
    assert_eq!(rows[2].formula.as_deref(), Some("2.0 m * sin((0.5235987755982988) * 1 rad)"));
}

#[test]
fn reads_what_a_test_printed() {
    let got = printed("hello\ntaricha reach 0.25\nECHO: \"taricha angle\", 1.22173\ntaricha bad x\n");
    assert_eq!((got.len(), got["reach"], got["angle"]), (2, 0.25, 1.22173));
    assert!(agrees(1.22173, 70f64.to_radians()) && !agrees(0.25, 0.26));
}

/// Python must come to the same as Taricha, brackets and all.
#[test]
fn python_agrees() {
    let text = "a = 3.5\nb = -2\nc = a - (b - 1) - 2 / (a / b) ^ 2\nd = -a ^ 2 + (-a) ^ 2 * 2 ^ -b\ne1 = atan2(a, b) + log(a) + log10(a) + max(a, b) + abs(b) + floor(a) + ceil(a) + exp(b)\nf = a / b * a / (b * a)\nh = (1 kN / 2 mm2) in MPa\n";
    let code = write(text, 0.0, Lang::Python).unwrap();
    let Ok(out) = std::process::Command::new("python3").args(["-c", &code]).output() else { return };
    let got = printed(&String::from_utf8_lossy(&out.stdout));
    for r in work(text, 0.0) {
        assert!(r.error.is_none(), "{r:?}");
        assert!(agrees(r.si, got[&r.name]), "{} is {}, Python says {}\n{code}", r.name, r.si, got[&r.name]);
    }
}

/// A project from someone else, or a script in an app, sends what it wants.
#[test]
fn an_app_sends_numbers_and_nothing_else() {
    let sheet = "width = 60 mm\nhalf = width / 2\n";
    let with = |name: &str, v: f64| with_inputs(sheet, &HashMap::from([(name.to_string(), v)]));
    for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(with("width", v), None);
    }
    // Not a name of the sheet, or one that it works out.
    for name in ["", "other", "half", "width = 1\nx", "__import__('os')"] {
        assert_eq!(with(name, 1.0), None, "{name}");
    }
    assert_eq!(with("width", 0.07).as_deref(), Some("width = 70 mm\nhalf = width / 2\n"));
    let row = |name: &str, text: Option<&str>, value: f64, unit: &str| Own { name: name.into(), text: text.map(Into::into), value, unit: unit.into() };
    let bad = [
        row("a\nb", None, 1.0, ""), row("x = 1", None, 1.0, ""), row("n", None, f64::NAN, ""), row("u", None, 1.0, "m\nevil = 1"),
        row("two", Some("1 mm\nevil = 2"), 0.001, "m^1"), row("code", Some("__import__('os').system('calc')"), 5.0, ""), row("lie", Some("60 mm"), 99.0, "m^1"),
    ];
    let (text, _) = from_app(&bad, 0.0);
    assert!(!text.contains("evil") && !text.contains("import") && !text.contains("60 mm"), "{text}");
    assert!(work(&text, 0.0).iter().all(|r| r.error.is_none() && r.si.is_finite()), "{text}");
}
