//! The program's icon.

/// A sun over a hill in a frame, drawn here so there is no file to ship.
pub fn icon() -> egui::IconData {
    const N: u32 = 64;
    let rgba = (0..N * N)
        .flat_map(|i| {
            let (x, y) = ((i % N) as f32, (i / N) as f32);
            let inside = |m: f32| x >= m && y >= m && x < N as f32 - m && y < N as f32 - m;
            let hill = y > 46.0 - 14.0 * ((x - 14.0) / 14.0).sin();
            let sun = (x - 44.0).powi(2) + (y - 20.0).powi(2) < 49.0;
            match () {
                () if !inside(3.0) => [0, 0, 0, 0],
                () if !inside(8.0) => [240, 240, 235, 255],
                () if hill => [58, 125, 68, 255],
                () if sun => [255, 205, 60, 255],
                () => [90, 160, 220, 255],
            }
        })
        .collect();
    egui::IconData { rgba, width: N, height: N }
}
