//! Lossless packing of one picture of raw values. Every picture stands on its own: that costs a
//! few percent compared with differences to the picture before, but a jump needs only one picture
//! and damage never reaches further than the picture it is in.
//!
//! Each value is predicted from its neighbours that are already known; only the error of the
//! prediction is stored, in Rice codes. Blocks of 16×8 pixels choose the best prediction and the
//! length of the codes.

const BLOCK_W: usize = 16;
const BLOCK_H: usize = 8;
/// Kinds of prediction a block can choose from (two bits).
const KINDS: usize = 4;
/// So many ones in a row announce a value stored as it is, with 16 bits.
const ESCAPE: u32 = 24;

/// Predictions from the left, upper, upper left and upper right neighbour.
#[inline(always)]
fn predict(cur: &[u16], w: usize, x: usize, y: usize) -> [i32; KINDS] {
    let at = |i: usize| cur[i] as i32;
    let i = y * w + x;
    let (l, u, ul, ur) = match (x, y) {
        (0, 0) => return [0; KINDS],
        (_, 0) => return [at(i - 1); KINDS],
        (0, _) => (at(i - w), at(i - w), at(i - w), at(i - w + (w > 1) as usize)),
        _ => (at(i - 1), at(i - w), at(i - w - 1), if x + 1 < w { at(i - w + 1) } else { at(i - w) }),
    };
    [
        // even surface with noise
        (l + u + ul + ur + 2) >> 2,
        (l + u + 1) >> 1,
        // edges
        (l + u - ul).clamp(l.min(u), l.max(u)),
        // slope along the row
        l + ((ur - ul) >> 1),
    ]
}

/// Error of a prediction as a small number without sign: 0, −1, 1, −2, 2 …
#[inline(always)]
fn fold(value: u16, predicted: i32) -> u16 {
    let d = value.wrapping_sub(predicted as u16) as i16;
    ((d << 1) ^ (d >> 15)) as u16
}

#[inline(always)]
fn unfold(z: u16, predicted: i32) -> u16 {
    let d = (z >> 1) ^ (z & 1).wrapping_neg();
    (predicted as u16).wrapping_add(d)
}

struct BitWriter<'a> {
    out: &'a mut Vec<u8>,
    buf: u64,
    n: u32,
}

impl BitWriter<'_> {
    /// At most 40 bits at once.
    #[inline(always)]
    fn put(&mut self, v: u64, bits: u32) {
        self.buf |= v << self.n;
        self.n += bits;
        while self.n >= 8 {
            self.out.push(self.buf as u8);
            self.buf >>= 8;
            self.n -= 8;
        }
    }

    fn end(self) {
        if self.n > 0 {
            self.out.push(self.buf as u8);
        }
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    at: usize,
    buf: u64,
    n: u32,
}

impl BitReader<'_> {
    /// Makes sure of 40 bits, with zeros after the end.
    #[inline(always)]
    fn fill(&mut self) {
        while self.n <= 56 {
            self.buf |= (self.data.get(self.at).copied().unwrap_or(0) as u64) << self.n;
            self.at += 1;
            self.n += 8;
        }
    }

    #[inline(always)]
    fn take(&mut self, bits: u32) -> u64 {
        let v = self.buf & ((1u64 << bits) - 1);
        self.buf >>= bits;
        self.n -= bits;
        v
    }

    /// More was read than there is.
    fn beyond(&self) -> bool {
        self.at * 8 - self.n as usize > self.data.len() * 8
    }
}

/// Appends the packed picture to `out`.
pub fn pack(raw: &[u16], w: usize, out: &mut Vec<u8>) {
    let h = raw.len() / w;
    let blocks = w.div_ceil(BLOCK_W);
    let mut bits = BitWriter { out, buf: 0, n: 0 };
    let mut choice = vec![(0usize, 0u32); blocks];
    let mut errors = vec![[0u16; KINDS]; w * BLOCK_H];
    for top in (0..h).step_by(BLOCK_H) {
        let rows = BLOCK_H.min(h - top);
        let mut sums = vec![[0u64; KINDS]; blocks];
        for y in 0..rows {
            for x in 0..w {
                let p = predict(raw, w, x, top + y);
                let v = raw[(top + y) * w + x];
                let e = &mut errors[y * w + x];
                let s = &mut sums[x / BLOCK_W];
                for k in 0..KINDS {
                    e[k] = fold(v, p[k]);
                    s[k] += e[k] as u64;
                }
            }
        }
        for (b, s) in sums.iter().enumerate() {
            let n = (BLOCK_W.min(w - b * BLOCK_W) * rows) as u64;
            // about the length with k fixed bits for each value
            let best = |s: u64| (0..16u32).map(|k| ((s >> k) + n * (k as u64 + 1), k)).min().unwrap();
            let (_, k, kind) = (0..KINDS).map(|i| (best(s[i]).0, best(s[i]).1, i)).min().unwrap();
            choice[b] = (kind, k);
            bits.put(kind as u64 | (k as u64) << 2, 6);
        }
        for y in 0..rows {
            for x in 0..w {
                let (kind, k) = choice[x / BLOCK_W];
                let z = errors[y * w + x][kind] as u64;
                let q = (z >> k) as u32;
                if q < ESCAPE {
                    bits.put((1u64 << q) - 1, q + 1);
                    bits.put(z & ((1 << k) - 1), k);
                } else {
                    bits.put((1u64 << ESCAPE) - 1, ESCAPE);
                    bits.put(z, 16);
                }
            }
        }
    }
    bits.end();
}

/// The picture again; `None` if the data does not fit.
pub fn unpack(data: &[u8], w: usize, h: usize) -> Option<Vec<u16>> {
    let mut raw = vec![0u16; w * h];
    let mut bits = BitReader { data, at: 0, buf: 0, n: 0 };
    let mut choice = vec![(0usize, 0u32); w.div_ceil(BLOCK_W)];
    for y in 0..h {
        if y % BLOCK_H == 0 {
            for c in &mut choice {
                bits.fill();
                *c = (bits.take(2) as usize, bits.take(4) as u32);
            }
        }
        for x in 0..w {
            let (kind, k) = choice[x / BLOCK_W];
            bits.fill();
            let q = (!bits.buf).trailing_zeros().min(ESCAPE);
            let z = if q < ESCAPE {
                bits.take(q + 1);
                (q as u64) << k | bits.take(k)
            } else {
                bits.take(ESCAPE);
                bits.take(16)
            };
            raw[y * w + x] = unfold(z as u16, predict(&raw, w, x, y)[kind]);
        }
        if bits.beyond() {
            return None;
        }
    }
    Some(raw)
}

/// CRC-32 (IEEE), goes on from `crc`; begin with 0.
pub fn crc32(crc: u32, data: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    !data.iter().fold(!crc, |c, b| TABLE[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Random numbers without a library.
    pub struct Random(pub u64);

    impl Random {
        pub fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
    }

    fn there_and_back(raw: &[u16], w: usize) -> usize {
        let mut out = vec![7u8; 3]; // is appended to what is there
        pack(raw, w, &mut out);
        assert!(out[..3] == [7; 3]);
        let h = raw.len() / w;
        assert!(unpack(&out[3..], w, h).unwrap() == raw, "{w}×{h}");
        out.len() - 3
    }

    #[test]
    fn every_bit_comes_back() {
        let mut r = Random(1);
        // all sizes around the blocks, from an even picture to pure chance
        for (w, h) in [(2, 2), (2, 9), (15, 8), (16, 8), (17, 7), (33, 17), (256, 192), (192, 256)] {
            for noise in [1u64, 2, 16, 300, 5000, 65536] {
                let raw: Vec<u16> = (0..w * h).map(|i| (19000 + (i % w) as u64 * 3 + r.next() % noise) as u16).collect();
                there_and_back(&raw, w);
            }
        }
        // the hardest values: everything flips between the ends of the range
        for f in [|i: usize| if i % 2 == 0 { 0 } else { u16::MAX }, |i| if i % 3 == 0 { 32768 } else { 32767 }, |i| if i == 77 { u16::MAX } else { 0 }, |i| (i * 40503) as u16] {
            there_and_back(&(0..64 * 48).map(f).collect::<Vec<u16>>(), 64);
        }
    }

    #[test]
    fn demo_picture_needs_less_than_half() {
        let mut scene = crate::sim::DemoScene::new();
        for t in [0.0, 3.0] {
            let f = scene.frame(t);
            let n = there_and_back(&f.raw, f.w);
            assert!(n * 2 < f.raw.len() * 2, "{n} Byte");
        }
    }

    #[test]
    fn damaged_data_never_panics() {
        let f = crate::sim::DemoScene::new().frame(0.0);
        let mut good = Vec::new();
        pack(&f.raw, f.w, &mut good);
        for n in [0, 1, 7, 100, good.len() / 2, good.len() - 1] {
            assert!(unpack(&good[..n], f.w, f.h).is_none(), "{n} Byte");
        }
        let mut r = Random(5);
        for _ in 0..40 {
            let mut b = good.clone();
            let at = r.next() as usize % b.len();
            b[at] = r.next() as u8;
            let _ = unpack(&b, f.w, f.h);
            let noise: Vec<u8> = (0..500).map(|_| r.next() as u8).collect();
            let _ = unpack(&noise, 64, 48);
        }
        let _ = unpack(&[0xFF; 200_000], 256, 192);
    }

    #[test]
    fn checksum_as_everywhere() {
        assert_eq!(crc32(0, b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(crc32(0, b"1234"), b"56789"), 0xCBF4_3926);
    }
}
