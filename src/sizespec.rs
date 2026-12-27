//! What can be typed at the resize prompt.

/// Rendering needs 16 bytes per pixel, so this is about 3 GB.
const MAX_PIXELS: f64 = 200e6;

/// `50%`, `800x600`, `800` (width) or `x600` (height); the last two keep the proportions.
pub fn parse(text: &str, (w, h): (u32, u32)) -> Result<(u32, u32), String> {
    const HELP: &str = "try 50%, 800x600, 800 or x600";
    let text = text.trim().to_lowercase();
    let (w, h) = (f64::from(w), f64::from(h));
    let pixels = |s: &str| {
        s.trim().parse::<u32>().ok().filter(|&v| v > 0).map(f64::from).ok_or_else(|| HELP.to_owned())
    };
    let (nw, nh) = if let Some(p) = text.strip_suffix('%') {
        let p: f64 = p.trim().parse().map_err(|_| HELP)?;
        if !p.is_finite() || p <= 0.0 {
            return Err(HELP.into());
        }
        (w * p / 100.0, h * p / 100.0)
    } else if let Some(nh) = text.strip_prefix('x') {
        let nh = pixels(nh)?;
        (w * nh / h, nh)
    } else if let Some((nw, nh)) = text.split_once('x') {
        (pixels(nw)?, pixels(nh)?)
    } else {
        let nw = pixels(&text)?;
        (nw, h * nw / w)
    };
    let (nw, nh) = (nw.round().max(1.0), nh.round().max(1.0));
    if nw * nh > MAX_PIXELS || nw.max(nh) > 65535.0 {
        return Err("that is too large".into());
    }
    Ok((nw as u32, nh as u32))
}
