use crate::bank::Reader;
use crate::Refusal;

// Written by tools/make_setups.py, which also describes it.
static TABLE: &[u8] = include_bytes!("setups.bin");

/// What an FSB5 bank leaves out about its Vorbis sound.
pub struct Setup {
    pub packet: Vec<u8>,
    /// As in the identification packet.
    pub block_sizes: u8,
}

/// The setup packet with this CRC32, or a refusal when the standard encoder makes none.
pub fn find(crc: u32) -> Result<Setup, Refusal> {
    let mut table = Reader(TABLE);
    let books = (0..table.u16()?).map(|_| read_bits(&mut table)).collect::<Result<Vec<_>, _>>()?;
    for _ in 0..table.u16()? {
        let is_wanted = table.u32()? == crc;
        let &[block_sizes, count] = table.take(2)? else { return Err(Refusal::Corrupt) };
        let numbers = table.take(usize::from(count) * 2)?;
        let rest = read_bits(&mut table)?;
        if !is_wanted {
            continue;
        }
        let mut packet = BitWriter { bytes: b"\x05vorbis".to_vec(), free: 0 };
        packet.push(&[count - 1], 8);
        for number in numbers.chunks_exact(2) {
            let (bits, len) = books[usize::from(u16::from_le_bytes([number[0], number[1]]))];
            packet.push(bits, len);
        }
        packet.push(rest.0, rest.1);
        return Ok(Setup { packet: packet.bytes, block_sizes });
    }
    Err(Refusal::NotSupported)
}

fn read_bits(table: &mut Reader<'static>) -> Result<(&'static [u8], usize), Refusal> {
    let len = usize::from(table.u16()?);
    Ok((table.take(len.div_ceil(8))?, len))
}

/// Puts pieces of any number of bits one after the other, the lowest bit of a byte first.
struct BitWriter {
    bytes: Vec<u8>,
    free: usize,    // Bits in the last byte.
}

impl BitWriter {
    /// The bits of `piece` after the first `len` must be zero.
    fn push(&mut self, piece: &[u8], len: usize) {
        let mut left = len;
        for &byte in piece {
            let count = left.min(8);
            if self.free > 0 {
                let used = 8 - self.free;
                *self.bytes.last_mut().unwrap() |= byte << used;
                if count > self.free {
                    self.bytes.push(byte >> self.free);
                }
            } else {
                self.bytes.push(byte);
            }
            self.free = (self.free + 8 - count) % 8;
            left -= count;
        }
    }
}
