//! Checks `verdict::de2000` against ArgyllCMS: reads a `colverify` printout ("n: L a b <=> L a b  de x") and prints the
//! largest difference between Argyll's delta E 2000 and ours. `cargo run --example de2000_check -- <colverify.txt>`.

fn main() {
    let path = std::env::args().nth(1).expect("give a colverify printout");
    let text = std::fs::read_to_string(&path).expect("cannot read the file");
    let (mut n, mut worst) = (0, 0.0f64);
    for line in text.lines() {
        let Some((pair, de)) = line.split_once(" de ") else {
            continue;
        };
        let Some((_, pair)) = pair.split_once(':') else {
            continue;
        };
        let Some((a, b)) = pair.split_once("<=>") else {
            continue;
        };
        let lab = |s: &str| -> Option<[f64; 3]> {
            let v: Vec<f64> = s
                .split_whitespace()
                .filter_map(|t| t.parse().ok())
                .collect();
            (v.len() == 3).then(|| [v[0], v[1], v[2]])
        };
        let (Some(a), Some(b), Ok(argyll)) = (lab(a), lab(b), de.trim().parse::<f64>()) else {
            continue;
        };
        let ours = monitor_calibrator::verdict::de2000(a, b);
        worst = worst.max((ours - argyll).abs());
        n += 1;
    }
    println!("{n} pairs, largest difference from Argyll {worst:.6}");
}
