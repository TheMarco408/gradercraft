//! Plain 8-bit images.

/// An 8-bit grey image, row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gray {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

/// An 8-bit RGB image, row by row from the top.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgb {
    pub width: usize,
    pub height: usize,
    /// `width * height * 3` bytes.
    pub data: Vec<u8>,
}

impl Rgb {
    /// The image turned around, its bottom right corner at the top left.
    pub fn upside_down(&self) -> Self {
        let pixels = self.data.as_chunks::<3>().0;
        Self {
            data: pixels.iter().rev().flatten().copied().collect(),
            ..*self
        }
    }

    /// An image of one colour.
    pub fn filled(width: usize, height: usize, colour: [u8; 3]) -> Self {
        let mut data = Vec::with_capacity(width * height * 3);
        for _ in 0..width * height {
            data.extend_from_slice(&colour);
        }
        Self {
            width,
            height,
            data,
        }
    }

    /// The part from `(left, top)` of the given size, cut to the image.
    /// `None` when nothing is left.
    pub fn crop(&self, left: usize, top: usize, width: usize, height: usize) -> Option<Self> {
        let right = (left + width).min(self.width);
        let bottom = (top + height).min(self.height);
        if left >= right || top >= bottom {
            return None;
        }
        let mut data = Vec::with_capacity((right - left) * (bottom - top) * 3);
        for y in top..bottom {
            let row = y * self.width * 3;
            data.extend_from_slice(&self.data[row + left * 3..row + right * 3]);
        }
        Some(Self {
            width: right - left,
            height: bottom - top,
            data,
        })
    }

    /// Copy `other` in with its top-left corner at `(left, top)`; what falls
    /// outside is left out.
    pub fn paste(&mut self, other: &Self, left: usize, top: usize) {
        if left >= self.width {
            return;
        }
        let width = other.width.min(self.width - left);
        for y in 0..other.height.min(self.height.saturating_sub(top)) {
            let to = ((top + y) * self.width + left) * 3;
            let from = y * other.width * 3;
            self.data[to..to + width * 3].copy_from_slice(&other.data[from..from + width * 3]);
        }
    }

    /// How dark each pixel is, 0 for white, by its darkest colour: coloured
    /// ink counts as much as black.
    pub fn darkness(&self) -> Gray {
        Gray {
            width: self.width,
            height: self.height,
            data: self
                .data
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| 255 - p[0].min(p[1]).min(p[2]))
                .collect(),
        }
    }

    /// Luma by the ITU-R 601 weights, as Pillow's `convert("L")`.
    pub fn to_gray(&self) -> Gray {
        Gray {
            width: self.width,
            height: self.height,
            data: self
                .data
                .as_chunks::<3>()
                .0
                .iter()
                .map(|p| {
                    let sum = u32::from(p[0]) * 19595
                        + u32::from(p[1]) * 38470
                        + u32::from(p[2]) * 7471
                        + 0x8000;
                    (sum >> 16) as u8
                })
                .collect(),
        }
    }
}

impl Gray {
    pub fn filled(width: usize, height: usize, value: u8) -> Self {
        Self {
            width,
            height,
            data: vec![value; width * height],
        }
    }

    #[inline]
    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.data[y * self.width + x]
    }

    /// Shrink to `width` x `height`, each pixel the mean of the area it
    /// covers (OpenCV's `INTER_AREA`).
    pub fn shrink(&self, width: usize, height: usize) -> Self {
        let columns = spans(self.width, width);
        let rows = spans(self.height, height);
        let mut data = Vec::with_capacity(width * height);
        let mut line = vec![0f32; width];
        for row in &rows {
            line.fill(0.0);
            let mut weight_y = 0.0;
            for &(y, wy) in row {
                weight_y += wy;
                let source = &self.data[y * self.width..(y + 1) * self.width];
                for (value, column) in line.iter_mut().zip(&columns) {
                    let mut sum = 0.0;
                    let mut total = 0.0;
                    for &(x, wx) in column {
                        sum += f32::from(source[x]) * wx;
                        total += wx;
                    }
                    *value += sum / total * wy;
                }
            }
            data.extend(line.iter().map(|v| (v / weight_y).round() as u8));
        }
        Self {
            width,
            height,
            data,
        }
    }
}

/// For each of `to` output pixels, the input pixels it covers and how much
/// of each.
fn spans(from: usize, to: usize) -> Vec<Vec<(usize, f32)>> {
    let scale = from as f64 / to as f64;
    (0..to)
        .map(|index| {
            let start = index as f64 * scale;
            let end = ((index + 1) as f64 * scale).min(from as f64);
            let first = start.floor() as usize;
            let last = (end.ceil() as usize).min(from).max(first + 1);
            (first..last)
                .map(|x| {
                    let covered = (end.min((x + 1) as f64) - start.max(x as f64)).max(1e-6);
                    (x, covered as f32)
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinking_averages_the_area() {
        let image = Gray {
            width: 4,
            height: 2,
            data: vec![0, 100, 200, 200, 100, 200, 0, 0],
        };
        let small = image.shrink(2, 1);
        assert_eq!(small.data, vec![100, 100]);
    }

    #[test]
    fn crops_stop_at_the_edge_and_paste_back() {
        let mut page = Rgb::filled(4, 4, [255; 3]);
        page.paste(&Rgb::filled(2, 2, [0; 3]), 3, 3);
        let corner = page.crop(2, 2, 10, 10).unwrap();
        assert_eq!((corner.width, corner.height), (2, 2));
        assert_eq!(corner.to_gray().data, vec![255, 255, 255, 0]);
        assert!(page.crop(4, 0, 1, 1).is_none());
    }
}
