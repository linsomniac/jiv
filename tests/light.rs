use jiv::light::{decode, encode, from_oklab, to_oklab};

/// The definition of sRGB, in double precision.
fn exact(v: f64) -> f64 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

#[test]
fn conversions_are_finer_than_sixteen_bits() {
    let step = 1.0 / 65535.0;
    for i in 0..=400_000 {
        // Up to well beyond white.
        let v = f64::from(i) / 200_000.0;
        let light = exact(v);
        assert!((f64::from(decode(v as f32)) - light).abs() < step / 20.0 * light.max(1.0), "decode {v}");
        assert!((f64::from(encode(light as f32)) - v).abs() < step / 20.0, "encode {v}");
    }
    assert_eq!([0.0, 1.0].map(decode), [0.0, 1.0]);
    assert_eq!([0.0, 1.0].map(encode), [0.0, 1.0]);
    assert_eq!(decode(-0.5), -decode(0.5));
    assert_eq!(encode(-0.5), -encode(0.5));
}

#[test]
fn oklab_there_and_back() {
    for c in [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.1, 0.9, 0.3], [2.0, 1.0, 0.5]] {
        let back = from_oklab(to_oklab(c));
        assert!((0..3).all(|i| (back[i] - c[i]).abs() < 2e-5), "{c:?} {back:?}");
    }
    // The reference value for red.
    let red = to_oklab([1.0, 0.0, 0.0]);
    assert!([0.627_955, 0.224_863, 0.125_846].iter().zip(red).all(|(a, b)| (a - b).abs() < 1e-4), "{red:?}");
}

#[test]
fn oklab_is_exact_for_very_dark_and_very_bright_colors_too() {
    for v in [0.0, 1e-30, 1e-6, 0.001, 0.18, 1.0, 7.0, 500.0, -0.02] {
        let l = to_oklab([v; 3])[0];
        let exact = f64::from(v).cbrt() as f32;
        assert!((l - exact).abs() <= exact.abs() * 2e-6, "{v}: {l} instead of {exact}");
    }
}
