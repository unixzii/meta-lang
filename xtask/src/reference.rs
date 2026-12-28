//! Independent arithmetic oracle for Semantics.meta.
pub fn integers() -> (Vec<String>, String) {
    let mut pairs = vec![
        (i32::MIN, -1),
        (i32::MIN, 1),
        (i32::MAX, 2),
        (-7, 3),
        (7, -3),
    ];
    let mut seed = 317u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as i32
    };
    for _ in 0..256 {
        let (a, b) = (next(), next());
        pairs.push((a, if b == 0 { 1 } else { b }));
    }

    // Every intermediate fits in i64. Truncate once at the end rather than
    // reusing the compiler's individual wrapping arithmetic operations.
    let mut args = Vec::new();
    let mut expected = Vec::new();
    for (a, b) in pairs {
        args.push(format!("{a},{b}"));
        let (a, b) = (i64::from(a), i64::from(b));
        let value = a * b + a / b - a % b - a;
        expected.push((value as i32).to_string());
    }
    (args, expected.join("\n"))
}
