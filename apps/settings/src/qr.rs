//! QR codes to show, for sharing a Wi-Fi network: bytes at the lowest error
//! correction level, as Android makes them, up to version 10 (271 bytes).
//! The longest Wi-Fi network takes less, with every character escaped.

/// A code's modules, row by row, without the quiet zone around it.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub size: usize,
    dark: Vec<bool>,
}

/// Per version from 1: data codewords in the code, error correction
/// codewords in a block, blocks.
const VERSIONS: [(usize, usize, usize); 10] = [
    (19, 7, 1),
    (34, 10, 1),
    (55, 15, 1),
    (80, 20, 1),
    (108, 26, 1),
    (136, 18, 2),
    (156, 20, 2),
    (194, 24, 2),
    (232, 30, 2),
    (274, 18, 4),
];

/// Per version from 1: the centres of the alignment patterns.
const ALIGNMENT: [&[usize]; 10] = [
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
];

/// The code that holds `data`; None when it does not fit.
pub fn encode(data: &[u8]) -> Option<Code> {
    let version = (1..=VERSIONS.len()).find(|version| {
        let count = if *version < 10 { 1 } else { 2 };
        // The mode takes 4 bits and the terminator at most 4.
        data.len() + count < VERSIONS[version - 1].0
    })?;
    let words = codewords(version, data);
    let plain = Canvas::new(version);
    (0..8)
        .map(|mask| {
            let mut canvas = plain.clone();
            canvas.write(&words, mask);
            canvas.write_format(mask);
            Code {
                size: canvas.size,
                dark: canvas.dark,
            }
        })
        .min_by_key(Code::penalty)
}

impl Code {
    pub fn dark(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }

    /// How hard the code is to read; the mask with the least is used.
    fn penalty(&self) -> usize {
        let size = self.size;
        let mut score = 0;
        for turned in [false, true] {
            let at = |a: usize, b: usize| {
                if turned {
                    self.dark(a, b)
                } else {
                    self.dark(b, a)
                }
            };
            for a in 0..size {
                let mut run = 1;
                for b in 1..=size {
                    if b < size && at(a, b) == at(a, b - 1) {
                        run += 1;
                    } else {
                        if run >= 5 {
                            score += run - 2;
                        }
                        run = 1;
                    }
                }
                // What looks like a corner square: 1011101 beside 4 light.
                for b in 0..size.saturating_sub(10) {
                    let seen = (0..11).fold(0u16, |seen, i| seen << 1 | u16::from(at(a, b + i)));
                    if matches!(seen, 0b10111010000 | 0b00001011101) {
                        score += 40;
                    }
                }
            }
        }
        for y in 1..size {
            for x in 1..size {
                let dark = self.dark(x, y);
                if dark == self.dark(x - 1, y)
                    && dark == self.dark(x, y - 1)
                    && dark == self.dark(x - 1, y - 1)
                {
                    score += 3;
                }
            }
        }
        let share = self.dark.iter().filter(|dark| **dark).count() * 100 / (size * size);
        score + share.abs_diff(50) / 5 * 10
    }
}

/// The data and its error correction, in the order they are drawn.
fn codewords(version: usize, data: &[u8]) -> Vec<u8> {
    let (room, correction, blocks) = VERSIONS[version - 1];
    let mut bits = Vec::with_capacity(room * 8);
    let mut push = |value: usize, count: usize| {
        bits.extend((0..count).rev().map(|bit| value >> bit & 1 == 1));
    };
    push(0b0100, 4);
    push(data.len(), if version < 10 { 8 } else { 16 });
    for byte in data {
        push(usize::from(*byte), 8);
    }
    push(0, 4);
    let mut words: Vec<u8> = bits
        .chunks(8)
        .map(|byte| byte.iter().fold(0, |word, bit| word << 1 | u8::from(*bit)))
        .collect();
    let used = words.len();
    words.extend([0xEC, 0x11].iter().cycle().take(room - used));

    // The longer blocks come last.
    let (short, longer) = (room / blocks, room % blocks);
    let mut rest = words.as_slice();
    let parts: Vec<&[u8]> = (0..blocks)
        .map(|block| {
            let long = usize::from(block >= blocks - longer);
            let (part, after) = rest.split_at(short + long);
            rest = after;
            part
        })
        .collect();
    let divisor = divisor(correction);
    let checks: Vec<Vec<u8>> = parts.iter().map(|part| remainder(part, &divisor)).collect();
    let mut out = Vec::with_capacity(room + correction * blocks);
    for ix in 0..=short {
        out.extend(parts.iter().filter_map(|part| part.get(ix)));
    }
    for ix in 0..correction {
        out.extend(checks.iter().map(|check| check[ix]));
    }
    out
}

/// The product in GF(2^8) over 0x11D.
fn times(a: u8, b: u8) -> u8 {
    (0..8).rev().fold(0u8, |product, bit| {
        let doubled = product << 1 ^ (product >> 7) * 0x1D;
        doubled ^ (b >> bit & 1) * a
    })
}

/// The Reed-Solomon divisor of `degree`, its leading 1 left out.
fn divisor(degree: usize) -> Vec<u8> {
    let mut out = vec![0; degree];
    out[degree - 1] = 1;
    let mut root = 1;
    for _ in 0..degree {
        for ix in 0..degree {
            out[ix] = times(out[ix], root);
            out[ix] ^= out.get(ix + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    out
}

fn remainder(data: &[u8], divisor: &[u8]) -> Vec<u8> {
    let mut left = vec![0; divisor.len()];
    for byte in data {
        let factor = byte ^ left[0];
        left.rotate_left(1);
        *left.last_mut().expect("a divisor has a degree") = 0;
        for (left, each) in left.iter_mut().zip(divisor) {
            *left ^= times(*each, factor);
        }
    }
    left
}

/// A code being drawn: `fixed` modules are patterns, which data goes around.
#[derive(Clone)]
struct Canvas {
    size: usize,
    dark: Vec<bool>,
    fixed: Vec<bool>,
}

impl Canvas {
    /// The patterns of `version`, with room kept for the format.
    fn new(version: usize) -> Self {
        let size = version * 4 + 17;
        let mut canvas = Self {
            size,
            dark: vec![false; size * size],
            fixed: vec![false; size * size],
        };
        for ix in 0..size {
            canvas.fix(6, ix, ix % 2 == 0);
            canvas.fix(ix, 6, ix % 2 == 0);
        }
        for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            for y in (cy as isize - 4)..=(cy as isize + 4) {
                for x in (cx as isize - 4)..=(cx as isize + 4) {
                    let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
                        continue;
                    };
                    if x < size && y < size {
                        let ring = x.abs_diff(cx).max(y.abs_diff(cy));
                        canvas.fix(x, y, ring != 2 && ring != 4);
                    }
                }
            }
        }
        let centres = ALIGNMENT[version - 1];
        let last = centres.len().saturating_sub(1);
        for (i, cy) in centres.iter().enumerate() {
            for (j, cx) in centres.iter().enumerate() {
                // The three corners have their squares.
                if matches!((i, j), (0, 0)) || (i, j) == (0, last) || (i, j) == (last, 0) {
                    continue;
                }
                for y in cy - 2..=cy + 2 {
                    for x in cx - 2..=cx + 2 {
                        canvas.fix(x, y, x.abs_diff(*cx).max(y.abs_diff(*cy)) != 1);
                    }
                }
            }
        }
        canvas.write_format(0);
        if version >= 7 {
            let mut rest = version;
            for _ in 0..12 {
                rest = rest << 1 ^ (rest >> 11) * 0x1F25;
            }
            let bits = version << 12 | rest;
            for ix in 0..18 {
                let dark = bits >> ix & 1 == 1;
                let (a, b) = (size - 11 + ix % 3, ix / 3);
                canvas.fix(a, b, dark);
                canvas.fix(b, a, dark);
            }
        }
        canvas
    }

    fn fix(&mut self, x: usize, y: usize, dark: bool) {
        self.dark[y * self.size + x] = dark;
        self.fixed[y * self.size + x] = true;
    }

    /// The error correction level and the mask, twice.
    fn write_format(&mut self, mask: usize) {
        // Level L is 01.
        let data = 0b01 << 3 | mask;
        let mut rest = data;
        for _ in 0..10 {
            rest = rest << 1 ^ (rest >> 9) * 0x537;
        }
        let bits = (data << 10 | rest) ^ 0x5412;
        let bit = |ix: usize| bits >> ix & 1 == 1;
        let size = self.size;
        for ix in 0..6 {
            self.fix(8, ix, bit(ix));
        }
        self.fix(8, 7, bit(6));
        self.fix(8, 8, bit(7));
        self.fix(7, 8, bit(8));
        for ix in 9..15 {
            self.fix(14 - ix, 8, bit(ix));
        }
        for ix in 0..8 {
            self.fix(size - 1 - ix, 8, bit(ix));
        }
        for ix in 8..15 {
            self.fix(8, size - 15 + ix, bit(ix));
        }
        self.fix(8, size - 8, true);
    }

    /// `words` in pairs of columns from the right, up and down in turn, with
    /// `mask` over them.
    fn write(&mut self, words: &[u8], mask: usize) {
        let size = self.size;
        let mut bits = words
            .iter()
            .flat_map(|word| (0..8).rev().map(move |bit| word >> bit & 1 == 1));
        let mut right = size - 1;
        let mut upward = true;
        loop {
            // The timing pattern's column is skipped.
            if right == 6 {
                right = 5;
            }
            for step in 0..size {
                let y = if upward { size - 1 - step } else { step };
                for x in [right, right - 1] {
                    if self.fixed[y * size + x] {
                        continue;
                    }
                    let flip = match mask {
                        0 => (x + y) % 2 == 0,
                        1 => y % 2 == 0,
                        2 => x % 3 == 0,
                        3 => (x + y) % 3 == 0,
                        4 => (x / 3 + y / 2) % 2 == 0,
                        5 => x * y % 2 + x * y % 3 == 0,
                        6 => (x * y % 2 + x * y % 3) % 2 == 0,
                        _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                    };
                    self.dark[y * size + x] = bits.next().unwrap_or(false) ^ flip;
                }
            }
            if right < 2 {
                break;
            }
            right -= 2;
            upward = !upward;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a reader makes of the code, drawn with its quiet zone.
    fn read(code: &Code) -> Option<Vec<u8>> {
        const MODULE: usize = 4;
        let side = (code.size + 8) * MODULE;
        let mut seen = rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| {
            let module = |at: usize| (at / MODULE).checked_sub(4).filter(|at| *at < code.size);
            match (module(x), module(y)) {
                (Some(x), Some(y)) if code.dark(x, y) => 0,
                _ => 255,
            }
        });
        let mut out = Vec::new();
        seen.detect_grids().first()?.decode_to(&mut out).ok()?;
        Some(out)
    }

    #[test]
    fn every_length_reads_back() {
        let mut sizes = std::collections::BTreeSet::new();
        for length in 1..=271 {
            let data: Vec<u8> = (0..length).map(|ix| b' ' + (ix * 7 % 90) as u8).collect();
            let code = encode(&data).expect("it fits");
            assert_eq!(
                read(&code).as_deref(),
                Some(data.as_slice()),
                "{length} bytes"
            );
            sizes.insert(code.size);
        }
        assert_eq!(sizes.len(), VERSIONS.len());
    }

    #[test]
    fn too_much_is_refused() {
        assert_eq!(encode(&[b'a'; 272]), None);
    }
}
