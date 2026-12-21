//! A small QR Code encoder (ISO/IEC 18004) for pairing links: byte mode,
//! error correction level M, versions 1–6 (up to 106 bytes). It follows the
//! structure of Project Nayuki's reference implementation.

/// A square grid of modules; `true` is dark. No quiet zone is included.
pub struct QrCode {
    pub size: usize,
    modules: Vec<bool>,
    function: Vec<bool>,
}

// Level M, indexed by version (index 0 unused).
const ECC_PER_BLOCK: [usize; 7] = [0, 10, 16, 26, 18, 24, 16];
const BLOCKS: [usize; 7] = [0, 1, 1, 1, 2, 2, 4];
const MAX_VERSION: usize = 6;

impl QrCode {
    pub fn encode(text: &str) -> Result<Self, String> {
        let data = text.as_bytes();
        let version = (1..=MAX_VERSION)
            .find(|&v| 4 + 8 + data.len() * 8 <= data_codewords(v) * 8)
            .ok_or("This link is too long for a pairing code.")?;
        let capacity = data_codewords(version) * 8;
        let mut bits = Vec::with_capacity(capacity);
        push_bits(&mut bits, 0b0100, 4);
        push_bits(&mut bits, data.len() as u32, 8);
        for &b in data {
            push_bits(&mut bits, b as u32, 8);
        }
        let terminator = (capacity - bits.len()).min(4);
        push_bits(&mut bits, 0, terminator);
        while bits.len() % 8 != 0 {
            bits.push(false);
        }
        let mut codewords: Vec<u8> = bits
            .chunks(8)
            .map(|c| c.iter().fold(0u8, |acc, &b| acc << 1 | b as u8))
            .collect();
        for pad in [0xEC, 0x11].into_iter().cycle() {
            if codewords.len() >= data_codewords(version) {
                break;
            }
            codewords.push(pad);
        }
        let all = add_ecc_and_interleave(version, &codewords);
        let size = version * 4 + 17;
        let mut qr = Self {
            size,
            modules: vec![false; size * size],
            function: vec![false; size * size],
        };
        qr.draw_function_patterns(version);
        qr.draw_codewords(&all);
        let mut best = (u32::MAX, 0);
        for mask in 0..8 {
            qr.apply_mask(mask);
            qr.draw_format_bits(mask);
            let penalty = qr.penalty();
            if penalty < best.0 {
                best = (penalty, mask);
            }
            qr.apply_mask(mask);
        }
        qr.apply_mask(best.1);
        qr.draw_format_bits(best.1);
        Ok(qr)
    }
    pub fn get(&self, x: usize, y: usize) -> bool {
        self.modules[y * self.size + x]
    }
    fn set_function(&mut self, x: usize, y: usize, dark: bool) {
        self.modules[y * self.size + x] = dark;
        self.function[y * self.size + x] = true;
    }
    fn draw_function_patterns(&mut self, version: usize) {
        let size = self.size;
        for i in 0..size {
            self.set_function(6, i, i % 2 == 0);
            self.set_function(i, 6, i % 2 == 0);
        }
        for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            for dy in -4i32..=4 {
                for dx in -4i32..=4 {
                    let (x, y) = (cx as i32 + dx, cy as i32 + dy);
                    if (0..size as i32).contains(&x) && (0..size as i32).contains(&y) {
                        let dist = dx.abs().max(dy.abs());
                        self.set_function(x as usize, y as usize, dist != 2 && dist != 4);
                    }
                }
            }
        }
        if version >= 2 {
            // One alignment pattern for versions 2–6, near the bottom right.
            let c = size - 7;
            for dy in -2i32..=2 {
                for dx in -2i32..=2 {
                    let dark = dx.abs().max(dy.abs()) != 1;
                    self.set_function((c as i32 + dx) as usize, (c as i32 + dy) as usize, dark);
                }
            }
        }
        self.draw_format_bits(0); // Reserve the format areas.
    }
    fn draw_format_bits(&mut self, mask: u32) {
        let size = self.size;
        // Level M is 0b00.
        let data = mask;
        let mut rem = data;
        for _ in 0..10 {
            rem = (rem << 1) ^ ((rem >> 9) * 0x537);
        }
        let bits = (data << 10 | rem) ^ 0x5412;
        let bit = |i: u32| (bits >> i) & 1 != 0;
        for i in 0..=5 {
            self.set_function(8, i, bit(i as u32));
        }
        self.set_function(8, 7, bit(6));
        self.set_function(8, 8, bit(7));
        self.set_function(7, 8, bit(8));
        for i in 9..15 {
            self.set_function(14 - i, 8, bit(i as u32));
        }
        for i in 0..8 {
            self.set_function(size - 1 - i, 8, bit(i as u32));
        }
        for i in 8..15 {
            self.set_function(8, size - 15 + i, bit(i as u32));
        }
        self.set_function(8, size - 8, true);
    }
    fn draw_codewords(&mut self, data: &[u8]) {
        let size = self.size as i32;
        let mut i = 0;
        let mut right = size - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for vert in 0..size {
                for j in 0..2 {
                    let x = (right - j) as usize;
                    let upward = (right + 1) & 2 == 0;
                    let y = if upward { size - 1 - vert } else { vert } as usize;
                    if !self.function[y * self.size + x] && i < data.len() * 8 {
                        self.modules[y * self.size + x] = (data[i >> 3] >> (7 - (i & 7))) & 1 != 0;
                        i += 1;
                    }
                }
            }
            right -= 2;
        }
    }
    fn apply_mask(&mut self, mask: u32) {
        for y in 0..self.size {
            for x in 0..self.size {
                let invert = match mask {
                    0 => (x + y) % 2 == 0,
                    1 => y % 2 == 0,
                    2 => x % 3 == 0,
                    3 => (x + y) % 3 == 0,
                    4 => (x / 3 + y / 2) % 2 == 0,
                    5 => x * y % 2 + x * y % 3 == 0,
                    6 => (x * y % 2 + x * y % 3) % 2 == 0,
                    _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
                };
                let k = y * self.size + x;
                if invert && !self.function[k] {
                    self.modules[k] = !self.modules[k];
                }
            }
        }
    }
    /// The standard's mask penalty: long runs, 2×2 blocks, finder-like
    /// patterns and dark/light imbalance.
    fn penalty(&self) -> u32 {
        let n = self.size;
        let mut score = 0;
        let lines = |row: bool| -> Vec<Vec<bool>> {
            (0..n)
                .map(|a| {
                    (0..n)
                        .map(|b| if row { self.get(b, a) } else { self.get(a, b) })
                        .collect()
                })
                .collect()
        };
        let finder = [true, false, true, true, true, false, true];
        for line in lines(true).into_iter().chain(lines(false)) {
            let mut run = 1;
            for i in 1..=n {
                if i < n && line[i] == line[i - 1] {
                    run += 1;
                } else {
                    if run >= 5 {
                        score += 3 + (run - 5) as u32;
                    }
                    run = 1;
                }
            }
            for start in 0..n.saturating_sub(6) {
                if line[start..start + 7] == finder {
                    let light = |from: isize| {
                        (from..from + 4).all(|i| i < 0 || i >= n as isize || !line[i as usize])
                    };
                    if light(start as isize - 4) || light(start as isize + 7) {
                        score += 40;
                    }
                }
            }
        }
        for y in 0..n - 1 {
            for x in 0..n - 1 {
                let c = self.get(x, y);
                if c == self.get(x + 1, y) && c == self.get(x, y + 1) && c == self.get(x + 1, y + 1)
                {
                    score += 3;
                }
            }
        }
        let dark = self.modules.iter().filter(|m| **m).count();
        let total = n * n;
        let k = ((dark * 20).abs_diff(total * 10))
            .div_ceil(total)
            .saturating_sub(1);
        score + k as u32 * 10
    }
}

fn push_bits(bits: &mut Vec<bool>, value: u32, count: usize) {
    for i in (0..count).rev() {
        bits.push((value >> i) & 1 != 0);
    }
}
fn raw_modules(version: usize) -> usize {
    let mut result = (16 * version + 128) * version + 64;
    if version >= 2 {
        let align = version / 7 + 2;
        result -= (25 * align - 10) * align - 55;
    }
    result
}
fn data_codewords(version: usize) -> usize {
    raw_modules(version) / 8 - ECC_PER_BLOCK[version] * BLOCKS[version]
}
fn add_ecc_and_interleave(version: usize, data: &[u8]) -> Vec<u8> {
    let blocks = BLOCKS[version];
    let ecc = ECC_PER_BLOCK[version];
    let raw = raw_modules(version) / 8;
    let short_blocks = blocks - raw % blocks;
    let short_len = raw / blocks;
    let divisor = rs_divisor(ecc);
    let mut split = vec![];
    let mut k = 0;
    for i in 0..blocks {
        let len = short_len - ecc + usize::from(i >= short_blocks);
        let mut block = data[k..k + len].to_vec();
        k += len;
        let check = rs_remainder(&block, &divisor);
        if i < short_blocks {
            block.push(0);
        }
        block.extend(check);
        split.push(block);
    }
    let mut out = vec![];
    for i in 0..split[0].len() {
        for (j, block) in split.iter().enumerate() {
            if i != short_len - ecc || j >= short_blocks {
                out.push(block[i]);
            }
        }
    }
    out
}
fn gf_mul(x: u8, y: u8) -> u8 {
    let mut z: u32 = 0;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= ((y as u32 >> i) & 1) * x as u32;
    }
    z as u8
}
fn rs_divisor(degree: usize) -> Vec<u8> {
    let mut result = vec![0u8; degree];
    result[degree - 1] = 1;
    let mut root = 1u8;
    for _ in 0..degree {
        for j in 0..degree {
            result[j] = gf_mul(result[j], root);
            if j + 1 < degree {
                result[j] ^= result[j + 1];
            }
        }
        root = gf_mul(root, 2);
    }
    result
}
fn rs_remainder(data: &[u8], divisor: &[u8]) -> Vec<u8> {
    let mut result = vec![0u8; divisor.len()];
    for &b in data {
        let factor = b ^ result.remove(0);
        result.push(0);
        for (r, d) in result.iter_mut().zip(divisor) {
            *r ^= gf_mul(*d, factor);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reed_solomon_matches_the_published_hello_world_1m_example() {
        let data = [
            32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17,
        ];
        assert_eq!(
            rs_remainder(&data, &rs_divisor(10)),
            [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]
        );
    }
    #[test]
    fn format_bits_match_the_standard_table_for_level_m() {
        let expected = [
            0b101010000010010,
            0b101000100100101,
            0b101111001111100,
            0b101101101001011,
            0b100010111111001,
            0b100000011001110,
            0b100111110010111,
            0b100101010100000,
        ];
        for (mask, want) in expected.into_iter().enumerate() {
            let qr = QrCode::encode("x").unwrap();
            let mut copy = QrCode {
                size: qr.size,
                modules: qr.modules.clone(),
                function: qr.function.clone(),
            };
            copy.draw_format_bits(mask as u32);
            assert_eq!(read_format(&copy), want, "mask {mask}");
        }
    }
    fn read_format(qr: &QrCode) -> u32 {
        let mut bits = 0;
        let mut put = |i: u32, dark: bool| bits |= (dark as u32) << i;
        for i in 0..=5 {
            put(i, qr.get(8, i as usize));
        }
        put(6, qr.get(8, 7));
        put(7, qr.get(8, 8));
        put(8, qr.get(7, 8));
        for i in 9..15 {
            put(i, qr.get(14 - i as usize, 8));
        }
        bits
    }
    /// Read a clean code back: format, unmask, codewords, blocks, check
    /// symbols and the byte-mode text.
    fn decode(qr: &QrCode) -> String {
        let format = read_format(qr) ^ 0x5412;
        assert_eq!(format >> 13, 0, "level M");
        let mask = (format >> 10) & 7;
        let mut copy = QrCode {
            size: qr.size,
            modules: qr.modules.clone(),
            function: qr.function.clone(),
        };
        copy.apply_mask(mask);
        let version = (qr.size - 17) / 4;
        let mut bits = vec![];
        let size = qr.size as i32;
        let mut right = size - 1;
        while right >= 1 {
            if right == 6 {
                right = 5;
            }
            for vert in 0..size {
                for j in 0..2 {
                    let x = (right - j) as usize;
                    let y = if (right + 1) & 2 == 0 {
                        size - 1 - vert
                    } else {
                        vert
                    } as usize;
                    if !copy.function[y * qr.size + x] {
                        bits.push(copy.get(x, y));
                    }
                }
            }
            right -= 2;
        }
        let raw = raw_modules(version) / 8;
        let codewords: Vec<u8> = bits[..raw * 8]
            .chunks(8)
            .map(|c| c.iter().fold(0u8, |a, &b| a << 1 | b as u8))
            .collect();
        let (blocks, ecc) = (BLOCKS[version], ECC_PER_BLOCK[version]);
        let short_blocks = blocks - raw % blocks;
        let short_len = raw / blocks;
        let mut split: Vec<Vec<u8>> = vec![vec![]; blocks];
        let mut k = 0;
        for i in 0..short_len + 1 {
            for (j, block) in split.iter_mut().enumerate() {
                // Short blocks have no data codeword at this position.
                if i != short_len - ecc || j >= short_blocks {
                    block.push(codewords[k]);
                    k += 1;
                }
            }
        }
        assert_eq!(k, raw);
        let mut data = vec![];
        for block in split {
            let (d, check) = block.split_at(block.len() - ecc);
            assert_eq!(rs_remainder(d, &rs_divisor(ecc)), check);
            data.extend_from_slice(d);
        }
        let bit = |i: usize| (data[i / 8] >> (7 - i % 8)) & 1;
        let read =
            |from: usize, n: usize| (from..from + n).fold(0usize, |a, i| a << 1 | bit(i) as usize);
        assert_eq!(read(0, 4), 0b0100, "byte mode");
        let len = read(4, 8);
        String::from_utf8((0..len).map(|i| read(12 + i * 8, 8) as u8).collect()).unwrap()
    }
    #[test]
    fn links_of_every_supported_length_read_back_exactly() {
        for len in [1, 14, 15, 30, 40, 62, 63, 84, 106] {
            let text: String = (0..len).map(|i| (b'a' + (i % 26) as u8) as char).collect();
            let qr = QrCode::encode(&text).unwrap();
            assert_eq!(decode(&qr), text, "length {len}");
            // Finder pattern corners and the dark module.
            assert!(qr.get(0, 0) && qr.get(qr.size - 1, 0) && qr.get(0, qr.size - 1));
            assert!(qr.get(8, qr.size - 8));
        }
        let link = "http://192.168.100.200:8765/#k=ABCDEFGHJKLMNPQRSTUVWX";
        let qr = QrCode::encode(link).unwrap();
        assert_eq!(qr.size, 33, "version 4");
        assert_eq!(decode(&qr), link);
        assert!(QrCode::encode(&"x".repeat(107)).is_err());
    }
}
