//! Pre-rendered frames for the animated header logo.
//!
//! The mark (a ring with a gap and a dot sitting in the gap) is rotated around
//! its vertical axis, like a product turning on a showcase turntable: the
//! silhouette narrows and widens, and the front face is brightened while the
//! back face is dimmed. Frames are pre-rendered into braille (UTF-8) and into a
//! plain ASCII fallback.

const FRAME_COUNT: usize = 36;
const WIDTH: usize = 24;
const HEIGHT: usize = 16;
const SAMPLES: usize = 96;
const THICKNESS: f64 = 0.09;
const Z_LAYERS: usize = 5;

pub struct LogoCell {
    pub ch: char,
    pub depth: f64,
}

pub struct Logo {
    unicode: Vec<Vec<Vec<LogoCell>>>,
    ascii: Vec<Vec<Vec<LogoCell>>>,
}

impl Default for Logo {
    fn default() -> Self {
        Self::new()
    }
}

impl Logo {
    pub fn new() -> Self {
        let mut unicode = Vec::with_capacity(FRAME_COUNT);
        let mut ascii = Vec::with_capacity(FRAME_COUNT);
        for index in 0..FRAME_COUNT {
            let angle = index as f64 / FRAME_COUNT as f64 * std::f64::consts::TAU;
            let grid = raster(angle);
            unicode.push(to_braille(&grid));
            ascii.push(to_ascii(&grid));
        }
        Self { unicode, ascii }
    }

    /// Four text rows for the current animation frame.
    pub fn frame(&self, tick: u64, unicode: bool) -> &[Vec<LogoCell>] {
        let frames = if unicode { &self.unicode } else { &self.ascii };
        &frames[(tick as usize) % frames.len()]
    }
}

/// Rotates the flat mark around the vertical axis. `None` means an empty screen
/// dot; `Some(z)` stores the front-most depth at that dot (positive = towards
/// the viewer).
fn raster(theta: f64) -> Vec<Vec<Option<f64>>> {
    let mut grid = vec![vec![None; WIDTH]; HEIGHT];
    let tilt = 20_f64.to_radians();
    let cos_theta = theta.cos();
    let sin_theta = theta.sin();
    let cos_tilt = tilt.cos();
    let sin_tilt = tilt.sin();

    for iy in 0..SAMPLES {
        let y = (iy as f64 / (SAMPLES - 1) as f64) * 2.0 - 1.0;
        for ix in 0..SAMPLES {
            let x = (ix as f64 / (SAMPLES - 1) as f64) * 2.0 - 1.0;
            if !in_mark(x, y) {
                continue;
            }

            for layer in 0..Z_LAYERS {
                // Give the flat mark a little thickness so it never collapses to
                // a single line when it turns edge-on.
                let z0 = if Z_LAYERS <= 1 {
                    0.0
                } else {
                    -THICKNESS + 2.0 * THICKNESS * layer as f64 / (Z_LAYERS as f64 - 1.0)
                };

                // Rotate around the vertical axis.
                let x1 = x * cos_theta + z0 * sin_theta;
                let z1 = -x * sin_theta + z0 * cos_theta;

                // Tilt towards the camera for a turntable view.
                let y2 = y * cos_tilt - z1 * sin_tilt;
                let z2 = y * sin_tilt + z1 * cos_tilt;

                // A touch of perspective: the front is slightly larger.
                let perspective = 1.0 + z2 * 0.12;
                let sx = (x1 * perspective * 0.5 + 0.5) * (WIDTH as f64 - 1.0);
                let sy = (0.5 - y2 * perspective * 0.5) * (HEIGHT as f64 - 1.0);
                if sx < 0.0 || sy < 0.0 || sx >= WIDTH as f64 || sy >= HEIGHT as f64 {
                    continue;
                }

                let cell_x = sx.round() as usize;
                let cell_y = sy.round() as usize;
                match grid[cell_y][cell_x] {
                    Some(previous) if previous >= z2 => {}
                    _ => grid[cell_y][cell_x] = Some(z2),
                }
            }
        }
    }
    grid
}

fn in_mark(x: f64, y: f64) -> bool {
    let radius = (x * x + y * y).sqrt();
    if (radius - 0.78).abs() <= 0.13 {
        let angle = y.atan2(x);
        let gap_center = -std::f64::consts::FRAC_PI_2;
        return angular_distance(angle, gap_center) > 0.70;
    }

    // The dot that sits in the gap (object space, top of the mark).
    let dx = x;
    let dy = y + 0.78;
    (dx * dx + dy * dy).sqrt() <= 0.15
}

fn angular_distance(a: f64, b: f64) -> f64 {
    let mut delta = (a - b) % std::f64::consts::TAU;
    if delta < 0.0 {
        delta += std::f64::consts::TAU;
    }
    if delta > std::f64::consts::PI {
        delta = std::f64::consts::TAU - delta;
    }
    delta
}

fn to_braille(grid: &[Vec<Option<f64>>]) -> Vec<Vec<LogoCell>> {
    // Bit positions inside one braille cell (2 columns x 4 rows).
    const BITS: [[u32; 4]; 2] = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]];
    let mut rows = Vec::with_capacity(HEIGHT / 4);
    for cell_y in 0..HEIGHT / 4 {
        let mut line = Vec::with_capacity(WIDTH / 2);
        for cell_x in 0..WIDTH / 2 {
            let mut bits = 0u32;
            let mut depth = f64::NEG_INFINITY;
            for dy in 0..4 {
                for dx in 0..2 {
                    if let Some(z) = grid[cell_y * 4 + dy][cell_x * 2 + dx] {
                        bits |= BITS[dx][dy];
                        if z > depth {
                            depth = z;
                        }
                    }
                }
            }
            if bits == 0 {
                line.push(LogoCell {
                    ch: ' ',
                    depth: -1.0,
                });
            } else {
                line.push(LogoCell {
                    ch: char::from_u32(0x2800 + bits).unwrap_or(' '),
                    depth,
                });
            }
        }
        rows.push(line);
    }
    rows
}

fn to_ascii(grid: &[Vec<Option<f64>>]) -> Vec<Vec<LogoCell>> {
    let mut rows = Vec::with_capacity(HEIGHT / 4);
    for cell_y in 0..HEIGHT / 4 {
        let mut line = Vec::with_capacity(WIDTH / 2);
        for cell_x in 0..WIDTH / 2 {
            let mut depth = f64::NEG_INFINITY;
            for dy in 0..4 {
                for dx in 0..2 {
                    if let Some(z) = grid[cell_y * 4 + dy][cell_x * 2 + dx] {
                        if z > depth {
                            depth = z;
                        }
                    }
                }
            }
            let ch = if depth == f64::NEG_INFINITY {
                ' '
            } else if depth > 0.3 {
                '#'
            } else if depth > -0.3 {
                '+'
            } else {
                '.'
            };
            line.push(LogoCell { ch, depth });
        }
        rows.push(line);
    }
    rows
}
