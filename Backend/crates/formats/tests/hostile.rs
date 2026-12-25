//! Files made to break the readers: cut off, with wrong bytes and huge numbers.
//! None may crash Taricha or keep it busy.
use std::io::Write;
use std::time::Instant;

/// The same "random" numbers each time.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        z.write_all(data).unwrap();
        let packed = z.finish().unwrap();
        let at = out.len() as u32;
        let mut head = vec![20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 1, 2, 3, 4];
        head.extend((packed.len() as u32).to_le_bytes());
        head.extend((data.len() as u32).to_le_bytes());
        head.extend((name.len() as u16).to_le_bytes());
        head.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&head);
        out.extend(name.as_bytes());
        out.extend(packed);
        list.extend(b"PK\x01\x02\x14\0");
        list.extend(&head);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (at, n) = (out.len() as u32, files.len() as u16);
    let long = list.len() as u32;
    out.extend(list);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(n.to_le_bytes());
    out.extend(n.to_le_bytes());
    out.extend(long.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

fn samples() -> Vec<(&'static str, Vec<u8>)> {
    let mut stl = vec![b' '; 80];
    stl.extend(2u32.to_le_bytes());
    for i in 0..24 {
        stl.extend((i as f32).to_le_bytes());
        if i % 12 == 11 { stl.extend([0, 0]); }
    }
    let mut blend = b"BLENDER-v300".to_vec();
    for code in [b"REND", b"OB\0\0", b"ME\0\0", b"TEST", b"DNA1", b"ENDB"] {
        blend.extend(code);
        blend.extend(40u32.to_le_bytes());
        blend.extend(1u64.to_le_bytes());
        blend.extend([0, 0, 0, 0, 1, 0, 0, 0]);
        blend.extend(b"SDNANAME\x02\0\0\0*next\0id\0TYPE\x01\0\0\0int\0TLEN\x04\0");
    }
    let png = {
        let mut p = b"junk\x89PNG\r\n\x1a\n".to_vec();
        for (n, d) in [(b"IHDR", vec![0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0]), (b"IDAT", vec![1; 8]), (b"IEND", vec![])] {
            p.extend((d.len() as u32).to_be_bytes());
            p.extend(n);
            p.extend(d);
            p.extend([0; 4]);
        }
        p
    };
    let mut wav = b"RIFF\x40\0\0\0WAVEfmt \x10\0\0\0\x01\0\x02\0\x44\xac\0\0\x10\xb1\x02\0\x04\0\x10\0data\x10\0\0\0".to_vec();
    wav.extend([0; 16]);
    let text = |s: &str| s.as_bytes().to_vec();
    vec![
        ("a.stl", stl),
        ("b.stl", text("solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid a\n")),
        ("a.obj", text("o a\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nf -1 -2 -3\n")),
        ("a.dxf", text("0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n5\n21\n5\n0\nARC\n10\n0\n20\n0\n40\n3\n50\n0\n51\n90\n0\nLWPOLYLINE\n90\n2\n70\n1\n10\n0\n20\n0\n42\n1\n10\n5\n20\n5\n0\nENDSEC\n0\nEOF\n")),
        ("a.step", text("ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1=PRODUCT('a','b','',(#2));\n#2=CARTESIAN_POINT('',(0.,1.,2.));\nENDSEC;\nEND-ISO-10303-21;\n")),
        ("a.ifc", text("ISO-10303-21;\nHEADER;\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCWALL('a',$,'Wall',$,$,$,$,$,$);\nENDSEC;\nEND-ISO-10303-21;\n")),
        ("a.gbr", text("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nX0Y0D02*\nX1000000Y0D01*\nM02*\n")),
        ("a.svg", text("<svg width=\"10mm\" height=\"5\" viewBox=\"0 0 1 1\"><g id=\"a\"><path d=\"M0 0\"/></g></svg>")),
        ("a.gcode", text("G21\nG1 X10 Y5 E1 F1200\nG1 Z0.4\n;LAYER:1\nM30\n")),
        ("a.wav", wav), ("a.csv", text("t,v\n0,1\n1,\"2\"\n")), ("a.xyz", text("2\nwater\nO 0 0 0\nH 1 0 0\n")),
        ("a.sla", text("<SCRIBUSUTF8NEW Version=\"1.5\"><DOCUMENT ANZPAGES=\"2\" PAGEWIDTH=\"10\"><PAGEOBJECT PTYPE=\"4\"/></DOCUMENT></SCRIBUSUTF8NEW>")),
        ("a.mlt", text("<mlt><profile width=\"10\" height=\"5\" frame_rate_num=\"25\" frame_rate_den=\"0\"/><playlist id=\"a\"><entry in=\"0\" out=\"9\"/></playlist></mlt>")),
        ("a.kdenlive", text("<mlt><producer id=\"a\" in=\"0\" out=\"5\"/><tractor id=\"t\"><track producer=\"a\"/></tractor></mlt>")),
        ("a.tscn", text("[gd_scene format=3]\n[node name=\"A\" type=\"Node\"]\nx = 1\n[node name=\"B\" parent=\".\"]\n")),
        ("a.xcf", b"gimp xcf v011\0\0\0\0\x10\0\0\0\x10\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x20\0\0\0\0\0\0\0\0".to_vec()),
        ("a.blend", blend), ("a.any", png),
        ("a.kicad_pcb", text("(kicad_pcb (version 1)\n  (net 1 \"GND\")\n  (footprint \"R\"\n    (at 1 2)\n    (property \"Reference\" \"R1\")\n  )\n)\n")),
        ("a.kicad_sch", text("(kicad_sch\n  (symbol (lib_id \"R\")\n    (at 1 2 0)\n    (property \"Reference\" \"R1\")\n  )\n)\n")),
        ("a.qgs", text("<qgis><layer-tree-layer name=\"a\" checked=\"Qt::Checked\" source=\"x\"/></qgis>")),
        ("a.fcstd", zip(&[("Document.xml", b"<Document><ObjectData Count=\"1\"><Object name=\"Box\"><Property name=\"Length\"><Float value=\"5\"/></Property><Part file=\"a.brp\"/></Object></ObjectData></Document>"), ("a.brp", b"x")])),
        ("a.kra", zip(&[("maindoc.xml", b"<DOC><IMAGE width=\"5\" height=\"5\"><layer name=\"a\" filename=\"l1\" visible=\"1\"/></IMAGE></DOC>"), ("mergedimage.png", b"\x89PNG"), ("a/layers/l1", b"x")])),
        ("a.xlsx", zip(&[("xl/workbook.xml", b"<sheets><sheet name=\"A\"/></sheets>"), ("xl/worksheets/sheet1.xml", b"x")])),
        ("a.3mf", zip(&[("3D/3dmodel.model", b"<model><object id=\"1\"><triangle v1=\"0\"/></object></model>")])),
    ]
}

/// 400 damaged copies of each kind of file, through everything that reads it.
#[test]
fn damaged_files_crash_nothing() {
    let dir = std::env::temp_dir().join(format!("taricha-hostile-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let mut slowest = (0.0, String::new());
    for (name, good) in samples() {
        let p = dir.join(name);
        for round in 0..400 {
            let mut b = good.clone();
            for _ in 0..dice.roll(4) + usize::from(round > 0) {
                let at = dice.roll(b.len());
                match dice.roll(6) {
                    0 => b.truncate(at),
                    1 if b.len() > at + 4 => b[at..at + 4].copy_from_slice(&[0xff, 0xff, 0xff, [0xff, 0x7f][dice.roll(2)]]),
                    2 => { b.splice(at..at, [b"99999999999999999999".as_slice(), b"-1", b"NaN", b"1e999", "\u{20ac}\u{0}".as_bytes(), b"\""][dice.roll(6)].iter().copied()); }
                    3 => { let n = dice.roll(b.len() - at); let piece = b[at..at + n].to_vec(); b.extend(piece); }
                    _ if at < b.len() => b[at] = dice.roll(256) as u8,
                    _ => {}
                }
                if b.is_empty() { break; }
            }
            let start = Instant::now();
            let ok = std::panic::catch_unwind(|| {
                let _ = formats::look::look(name, &b);
                std::fs::write(&p, &b).unwrap();
                let _ = formats::inspect::inspect(&p);
                let _ = formats::inspect::numbers(&p, 1000);
                for end in ["step", "ifc", "dxf", "gbr"] {
                    let _ = formats::write::convert(&p, &dir.join(format!("out-{round}.{end}")));
                }
            });
            assert!(ok.is_ok(), "{name} round {round}: {:?}", String::from_utf8_lossy(&b));
            let took = start.elapsed().as_secs_f64();
            if took > slowest.0 { slowest = (took, format!("{name} round {round}")); }
        }
    }
    println!("slowest: {slowest:?}");
    assert!(slowest.0 < 5.0, "{slowest:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A few MB made to take minutes: many layers in a list, each looked up in a
/// long table, and one small file that unpacks to gigabytes.
#[test]
fn small_files_that_blow_up_end_soon() {
    let many = |head: &str, one: &str| format!("{head}{}", one.repeat(400_000)).into_bytes();
    let names: Vec<String> = (0..19_000).map(|i| format!("a/layers/{i}")).collect();
    let mut kra: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), b"x".as_slice())).collect();
    let doc = many("<DOC><IMAGE>", "<layer name=\"a\" filename=\"no\"/>");
    kra.push(("maindoc.xml", &doc));
    let sheets = many("", "<sheet name=\"a\"/>");
    let mut xlsx: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), b"x".as_slice())).collect();
    xlsx.push(("xl/workbook.xml", &sheets));
    let nothing = vec![0u8; 200 << 20];
    for (name, b) in [("a.kra", zip(&kra)), ("a.xlsx", zip(&xlsx)), ("b.kra", zip(&[("maindoc.xml", &nothing)]))] {
        let start = Instant::now();
        formats::look::look(name, &b);
        let took = start.elapsed().as_secs_f64();
        println!("{name}: {} KB, {took:.1} s", b.len() / 1024);
        assert!(took < 10.0, "{name} took {took:.0} s");
    }
}

/// The most memory this process has used so far, in MB.
#[cfg(target_os = "linux")]
fn most_memory() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    s.lines().find_map(|l| l.strip_prefix("VmHWM:")).and_then(|l| l.trim().trim_end_matches(" kB").parse::<u64>().ok()).unwrap() / 1024
}

/// Lists in which every name is new, a fact said over and over, and a list of
/// fields that repeats one endless name.
#[test]
fn endless_lists_end_soon() {
    let mut wrong = Vec::new();
    let mut time = |what: &str, name: &str, bytes: Vec<u8>| {
        let start = Instant::now();
        let look = formats::look::look(name, &bytes);
        let took = start.elapsed().as_secs_f64();
        println!("{what}: {} KB, {took:.1} s, {} facts", bytes.len() / 1024, look.facts.len());
        if took > 10.0 { wrong.push(format!("{what} took {took:.0} s")); }
        if look.facts.len() > 100 { wrong.push(format!("{what} gave {} facts", look.facts.len())); }
    };
    time("tools", "a.gcode", (0..150_000).flat_map(|n| format!("T{n}\n").into_bytes()).collect());
    let step = |rows: String| format!("ISO-10303-21;\n{rows}").into_bytes();
    time("products", "a.step", step((0..400_000).map(|n| format!("#1=PRODUCT('{n:06}');\n")).collect()));
    time("schemas", "a.step", step("FILE_SCHEMA('a');\n".repeat(200_000)));
    let names: Vec<String> = (0..19_000).map(|i| format!("{i}/m")).collect();
    let mut kra: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), b"x".as_slice())).collect();
    let layers = format!("<DOC>{}", "<layer name=\"a\" filename=\"m\"/>".repeat(3000)).into_bytes();
    kra.push(("maindoc.xml", &layers));
    time("layers", "a.kra", zip(&kra));
    #[cfg(target_os = "linux")]
    {
        let long = vec![b'a'; 1 << 20];
        let mut dna = b"SDNANAME\x00\0\0\0TYPE\x01\0\0\0".to_vec();
        dna.extend(&long);
        dna.push(0);
        while !dna.len().is_multiple_of(4) { dna.push(0); }
        dna.extend(b"TLEN\x04\0\0\0STRC");
        dna.extend(2000u32.to_le_bytes());
        dna.extend([0; 8000]);
        let mut blend = b"BLENDER-v300DNA1".to_vec();
        blend.extend((dna.len() as u32).to_le_bytes());
        blend.extend([0; 16]);
        blend.extend(dna);
        time("fields", "a.blend", blend);
        // Lists of nothing: each entry takes far more memory than its byte in the file.
        let empty = 30_000_000u32;
        let mut dna = b"SDNANAME".to_vec();
        dna.extend(empty.to_le_bytes());
        dna.resize(dna.len() + empty as usize, 0);
        let mut blend = b"BLENDER-v300DNA1".to_vec();
        blend.extend((dna.len() as u32).to_le_bytes());
        blend.extend([0; 16]);
        blend.extend(dna);
        time("no names", "a.blend", blend);
        time("columns", "a.csv", vec![b','; empty as usize]);
        time("drawing layers", "a.dxf", [b"0\nSECTION\n2\nTABLES\n0\nLAYER\n".to_vec(), b"2\nab\n".repeat(empty as usize / 5)].concat());
        println!("memory: {} MB", most_memory());
        if most_memory() > 400 { wrong.push(format!("used {} MB", most_memory())); }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
