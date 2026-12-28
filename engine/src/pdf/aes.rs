//! Encrypts with AES, block after block, each of them mixed with the one before (CBC). Locked PDFs need nothing else.
//!
//! The usual crate works on several blocks at the same time, so that nobody can learn anything from how long it takes.
//! Here, each block has to wait for the one before, and making a password's key takes hundreds of thousands of them.
//! With a table, that is about six times faster. Its timing could only help somebody who watches the memory of the same
//! computer at the right moment, for a key that is used for a single file.

const BLOCK: usize = 16;
pub type Block = [u8; BLOCK];

/// What a byte does to the four bytes of a column: twice its substitute, the substitute itself two times, and three times
/// the substitute.
static COLUMNS: [u32; 256] = columns();

const fn columns() -> [u32; 256] {
    let mut columns = [0; 256];
    // All numbers but 0 take turns in `p`, and `q` is always the number that gives 1 when multiplied with it.
    let (mut p, mut q) = (1u8, 1u8);
    loop {
        p ^= double(p);
        q ^= q << 1;
        q ^= q << 2;
        q ^= q << 4;
        if q & 0x80 != 0 {
            q ^= 9;
        }
        let mixed = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4);
        columns[p as usize] = column(mixed ^ 0x63);
        if p == 1 {
            columns[0] = column(0x63);
            return columns;
        }
    }
}

const fn column(substitute: u8) -> u32 {
    let twice = double(substitute);
    u32::from_be_bytes([twice, substitute, substitute, twice ^ substitute])
}

const fn double(byte: u8) -> u8 {
    byte << 1 ^ if byte & 0x80 == 0 { 0 } else { 0x1B }
}

/// One column after a round. Each of its bytes comes from another column.
#[inline(always)]
fn mix(a: u32, b: u32, c: u32, d: u32) -> u32 {
    COLUMNS[(a >> 24) as usize]
        ^ COLUMNS[(b >> 16 & 0xFF) as usize].rotate_right(8)
        ^ COLUMNS[(c >> 8 & 0xFF) as usize].rotate_right(16)
        ^ COLUMNS[(d & 0xFF) as usize].rotate_right(24)
}

/// The same for the last round, which only has substitutes. They are in the middle of what the table has.
#[inline(always)]
fn finish(a: u32, b: u32, c: u32, d: u32) -> u32 {
    (COLUMNS[(a >> 24) as usize] & 0x00FF_0000) << 8
        | COLUMNS[(b >> 16 & 0xFF) as usize] & 0x00FF_0000
        | COLUMNS[(c >> 8 & 0xFF) as usize] & 0x0000_FF00
        | (COLUMNS[(d & 0xFF) as usize] & 0x0000_FF00) >> 8
}

/// A key, ready to be used.
pub struct Aes(Vec<[u32; 4]>);

impl Aes {
    /// The key has 16 or 32 bytes.
    pub fn new(key: &[u8]) -> Aes {
        let length = key.len() / 4;
        let mut words: Vec<u32> = key.as_chunks().0.iter().map(|word| u32::from_be_bytes(*word)).collect();
        let mut round = 1;
        for i in length..4 * (length + 7) {
            let mut word = words[i - 1];
            if i % length == 0 {
                word = word.rotate_left(8);
                word = finish(word, word, word, word) ^ u32::from(round) << 24;
                round = double(round);
            } else if length > 6 && i % length == 4 {
                word = finish(word, word, word, word);
            }
            words.push(words[i - length] ^ word);
        }
        Aes(words.as_chunks().0.to_vec())
    }

    /// Encrypts whole blocks. What comes before the first one makes sure that the same content never looks the same.
    pub fn encrypt(&self, before: &Block, bytes: &mut [u8]) {
        let [first, others @ .., last] = &self.0[..] else { return };
        let word = |block: &Block, i: usize| u32::from_be_bytes([block[i], block[i + 1], block[i + 2], block[i + 3]]);
        // As single variables, because Java is several times slower with lists.
        let (mut a, mut b, mut c, mut d) = (word(before, 0), word(before, 4), word(before, 8), word(before, 12));
        let (blocks, rest) = bytes.as_chunks_mut::<BLOCK>();
        assert!(rest.is_empty(), "there are only whole blocks");
        for block in blocks {
            a ^= word(block, 0) ^ first[0];
            b ^= word(block, 4) ^ first[1];
            c ^= word(block, 8) ^ first[2];
            d ^= word(block, 12) ^ first[3];
            for key in others {
                (a, b, c, d) = (
                    mix(a, b, c, d) ^ key[0],
                    mix(b, c, d, a) ^ key[1],
                    mix(c, d, a, b) ^ key[2],
                    mix(d, a, b, c) ^ key[3],
                );
            }
            (a, b, c, d) = (
                finish(a, b, c, d) ^ last[0],
                finish(b, c, d, a) ^ last[1],
                finish(c, d, a, b) ^ last[2],
                finish(d, a, b, c) ^ last[3],
            );
            for (bytes, word) in block.as_chunks_mut().0.iter_mut().zip([a, b, c, d]) {
                *bytes = word.to_be_bytes();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap()).collect()
    }

    /// The examples of the standards FIPS 197 (a single block) and SP 800-38A (CBC).
    #[test]
    fn encrypts_like_the_examples_of_the_standard() {
        let text = "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e51\
                    30c81c46a35ce411e5fbc1191a0a52eff69f2445df4f9b17ad2b417be66c3710";
        let counted = "000102030405060708090a0b0c0d0e0f";
        let nothing = "00000000000000000000000000000000";
        for (key, before, text, expected) in [
            (counted, nothing, "00112233445566778899aabbccddeeff", "69c4e0d86a7b0430d8cdb78070b4c55a"),
            (
                "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
                nothing,
                "00112233445566778899aabbccddeeff",
                "8ea2b7ca516745bfeafc49904b496089",
            ),
            (
                "2b7e151628aed2a6abf7158809cf4f3c",
                counted,
                text,
                "7649abac8119b246cee98e9b12e9197d5086cb9b507219ee95db113a917678b2\
                 73bed6b8e3c1743b7116e69e222295163ff1caa1681fac09120eca307586e1a7",
            ),
            (
                "603deb1015ca71be2b73aef0857d77811f352c073b6108d72d9810a30914dff4",
                counted,
                text,
                "f58c4c04d6e5f1ba779eabfb5f7bfbd69cfc4e967edb808d679f777bc6702c7d\
                 39f23369a9d9bacfa530e26304231461b2eb05e2c39be9fcda6c19078c6a9d1b",
            ),
        ] {
            let mut block = bytes(text);
            Aes::new(&bytes(key)).encrypt(&bytes(before).try_into().unwrap(), &mut block);
            assert_eq!(block, bytes(expected));
        }
    }
}
