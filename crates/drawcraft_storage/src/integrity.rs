//! Streaming CRC32C (Castagnoli), for accidental corruption detection, not
//! authentication/encryption. No whole-document allocation required.
use std::io::{self, Read, Write};
// Slicing-by-eight uses eight small lookup tables to avoid a serialized
// dependency on every byte of a large image. It is portable safe Rust and
// computes the same Castagnoli polynomial on x86, ARM and RISC-V.
const fn tables() -> [[u32; 256]; 8] {
    let mut result = [[0; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0x82f63b78
            } else {
                crc >> 1
            };
            bit += 1;
        }
        result[0][i] = crc;
        i += 1;
    }
    let mut n = 1;
    while n < 8 {
        let mut j = 0;
        while j < 256 {
            let previous = result[n - 1][j];
            result[n][j] = (previous >> 8) ^ result[0][(previous & 255) as usize];
            j += 1;
        }
        n += 1;
    }
    result
}
const TABLES: [[u32; 256]; 8] = tables();
struct Crc(u32);
impl Default for Crc {
    fn default() -> Self {
        Self(u32::MAX)
    }
}
impl Crc {
    fn update(&mut self, bytes: &[u8]) {
        let mut crc = self.0;
        let (words, tail) = bytes.as_chunks::<8>();
        for word in words {
            let a = (u32::from_le_bytes([word[0], word[1], word[2], word[3]]) ^ crc).to_le_bytes();
            crc = TABLES[7][a[0] as usize]
                ^ TABLES[6][a[1] as usize]
                ^ TABLES[5][a[2] as usize]
                ^ TABLES[4][a[3] as usize]
                ^ TABLES[3][word[4] as usize]
                ^ TABLES[2][word[5] as usize]
                ^ TABLES[1][word[6] as usize]
                ^ TABLES[0][word[7] as usize];
        }
        for &byte in tail {
            crc = (crc >> 8) ^ TABLES[0][((crc ^ u32::from(byte)) & 0xff) as usize];
        }
        self.0 = crc;
    }
    fn checksum(&self) -> u32 {
        !self.0
    }
}
pub(super) struct ChecksumWriter<W> {
    inner: W,
    crc: Crc,
}
impl<W> ChecksumWriter<W> {
    pub(super) fn new(inner: W) -> Self {
        Self {
            inner,
            crc: Crc::default(),
        }
    }
    pub(super) fn checksum(&self) -> u32 {
        self.crc.checksum()
    }
}
impl<W: Write> Write for ChecksumWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let count = self.inner.write(buf)?;
        self.crc.update(&buf[..count]);
        Ok(count)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
pub(super) struct ChecksumReader<R> {
    inner: R,
    crc: Crc,
}
impl<R> ChecksumReader<R> {
    pub(super) fn new(inner: R) -> Self {
        Self {
            inner,
            crc: Crc::default(),
        }
    }
    pub(super) fn checksum(&self) -> u32 {
        self.crc.checksum()
    }
}
impl<R: Read> Read for ChecksumReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buf)?;
        self.crc.update(&buf[..count]);
        Ok(count)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn castagnoli_reference_vector_and_streaming_agree() {
        let mut bytes = Vec::new();
        let mut writer = ChecksumWriter::new(&mut bytes);
        writer.write_all(b"123").unwrap();
        writer.write_all(b"456789").unwrap();
        assert_eq!(writer.checksum(), 0xe3069283);
        let mut reader = ChecksumReader::new(bytes.as_slice());
        let mut output = Vec::new();
        reader.read_to_end(&mut output).unwrap();
        assert_eq!(output, b"123456789");
        assert_eq!(reader.checksum(), 0xe3069283);
    }
    #[test]
    fn sliced_checksum_matches_independent_bitwise_oracle_at_every_split() {
        fn bitwise(bytes: &[u8]) -> u32 {
            let mut crc = u32::MAX;
            for &byte in bytes {
                crc ^= u32::from(byte);
                for _ in 0..8 {
                    crc = if crc & 1 != 0 {
                        (crc >> 1) ^ 0x82f63b78
                    } else {
                        crc >> 1
                    };
                }
            }
            !crc
        }
        let bytes: Vec<u8> = (0..4099).map(|i| ((i * 17 + 31) % 256) as u8).collect();
        for length in [0, 1, 7, 8, 9, 31, 32, 33, 255, 4099] {
            let input = &bytes[..length];
            let expected = bitwise(input);
            for split in 0..=length.min(32) {
                let mut crc = Crc::default();
                crc.update(&input[..split]);
                crc.update(&input[split..]);
                assert_eq!(crc.checksum(), expected);
            }
        }
    }
}
