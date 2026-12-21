//! Explicit graph data and raster output; percentages retain full-precision CSV fractions.
use crate::{
    media::Frame,
    tilt::{TiltAxis, TiltFrame},
};
pub fn csv(frames: &[TiltFrame]) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("Run a complete tilt sweep first.".into());
    }
    let mut s =
        String::from("axis,angle_deg,scope,iso,cosine,window,head_shadow,unresolved,pixels\r\n");
    for f in frames {
        for (scope, value) in [("whole", Some(f.whole)), ("table", f.table)] {
            if let Some(v) = value {
                s.push_str(&format!(
                    "{:?},{},{scope},{:.12},{:.12},{:.12},{:.12},{:.12},{}\r\n",
                    f.axis,
                    f.angle,
                    v.values[0],
                    v.values[1],
                    v.values[2],
                    v.values[3],
                    v.unresolved,
                    v.pixels
                ));
            }
        }
    }
    Ok(s.into_bytes())
}
fn pixel(im: &mut Frame, x: i32, y: i32, c: [u8; 3]) {
    if x >= 0 && y >= 0 && x < im.width as i32 && y < im.height as i32 {
        let p = (y as usize * im.width as usize + x as usize) * 4;
        im.rgba[p..p + 3].copy_from_slice(&c);
    }
}
fn line(im: &mut Frame, a: (i32, i32), b: (i32, i32), c: [u8; 3]) {
    let (mut x, mut y) = a;
    let dx = (b.0 - x).abs();
    let sx = if x < b.0 { 1 } else { -1 };
    let dy = -(b.1 - y).abs();
    let sy = if y < b.1 { 1 } else { -1 };
    let mut e = dx + dy;
    loop {
        pixel(im, x, y, c);
        if (x, y) == b {
            break;
        }
        let e2 = e * 2;
        if e2 >= dy {
            e += dy;
            x += sx;
        }
        if e2 <= dx {
            e += dx;
            y += sy;
        }
    }
}
fn glyph(c: char) -> [u8; 7] {
    match c {
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 14],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '%' => [17, 2, 4, 4, 8, 16, 17],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        _ => [0; 7],
    }
}
fn text(im: &mut Frame, x: i32, y: i32, s: &str, c: [u8; 3], scale: i32) {
    for (i, ch) in s.chars().enumerate() {
        for (row, bits) in glyph(ch).into_iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    for a in 0..scale {
                        for b in 0..scale {
                            pixel(
                                im,
                                x + (i as i32 * 6 + col) * scale + a,
                                y + row as i32 * scale + b,
                                c,
                            );
                        }
                    }
                }
            }
        }
    }
}
pub fn png(frames: &[TiltFrame], table: bool) -> Result<Vec<u8>, String> {
    if frames.is_empty() {
        return Err("Run a complete tilt sweep first.".into());
    }
    let mut im = Frame {
        width: 1600,
        height: 800,
        rgba: [24, 30, 40, 255].repeat(1600 * 800),
    };
    let colors = [
        [210, 225, 240],
        [245, 215, 85],
        [255, 133, 65],
        [224, 102, 220],
    ];
    text(
        &mut im,
        45,
        24,
        "GEMCRAFT TILT PERFORMANCE - UNIT WHITE",
        [230; 3],
        3,
    );
    for (i, s) in ["ISO", "COS", "WINDOW", "SHADOW"].iter().enumerate() {
        text(&mut im, 60 + i as i32 * 380, 65, s, colors[i], 2);
    }
    for (axis, left) in [(TiltAxis::X, 80), (TiltAxis::Y, 870)] {
        let (top, bottom, right) = (140, 710, left + 640);
        let data = frames.iter().filter(|f| f.axis == axis).collect::<Vec<_>>();
        if data.is_empty() {
            continue;
        }
        let min = data.iter().map(|f| f.angle).min().unwrap();
        let max = data.iter().map(|f| f.angle).max().unwrap();
        text(
            &mut im,
            left,
            105,
            if axis == TiltAxis::X {
                "X TILT"
            } else {
                "Y TILT"
            },
            [220; 3],
            2,
        );
        for i in 0..=5 {
            let y = bottom - (bottom - top) * i / 5;
            line(&mut im, (left, y), (right, y), [67, 75, 86]);
            text(
                &mut im,
                left - 55,
                y - 7,
                &format!("{}", i * 20),
                [180; 3],
                2,
            );
        }
        for i in 0..=4 {
            let x = left + (right - left) * i / 4;
            line(&mut im, (x, top), (x, bottom), [67, 75, 86]);
            let angle = min + (max - min) * i / 4;
            text(
                &mut im,
                x - 15,
                bottom + 18,
                &angle.to_string(),
                [180; 3],
                2,
            );
        }
        let pos = |f: &TiltFrame, v: f64| {
            (
                left + ((f.angle - min) as f64 / (max - min).max(1) as f64 * (right - left) as f64)
                    as i32,
                bottom - (v.clamp(0., 1.) * (bottom - top) as f64) as i32,
            )
        };
        for (j, color) in colors.iter().enumerate() {
            for pair in data.windows(2) {
                line(
                    &mut im,
                    pos(pair[0], pair[0].whole.values[j]),
                    pos(pair[1], pair[1].whole.values[j]),
                    *color,
                );
                if table && let (Some(a), Some(b)) = (pair[0].table, pair[1].table) {
                    let p = pos(pair[0], a.values[j]);
                    let q = pos(pair[1], b.values[j]);
                    for k in (0..20).step_by(2) {
                        line(
                            &mut im,
                            (p.0 + (q.0 - p.0) * k / 20, p.1 + (q.1 - p.1) * k / 20),
                            (
                                p.0 + (q.0 - p.0) * (k + 1) / 20,
                                p.1 + (q.1 - p.1) * (k + 1) / 20,
                            ),
                            *color,
                        );
                    }
                }
            }
        }
    }
    text(
        &mut im,
        80,
        765,
        if table {
            "DASHED - TABLE ONLY     ANGLES IN DEGREES"
        } else {
            "ANGLES IN DEGREES     VALUES IN PERCENT"
        },
        [180; 3],
        2,
    );
    im.png()
}
pub fn caption(frame: &mut Frame, label: &str) {
    let y = frame.height.saturating_sub(22) as i32;
    for row in y..frame.height as i32 {
        for col in 0..frame.width as i32 {
            pixel(frame, col, row, [10, 14, 20]);
        }
    }
    text(frame, 8, y + 3, label, [235; 3], 1);
}
