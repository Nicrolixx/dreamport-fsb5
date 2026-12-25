use crate::Refusal;

const BLOCK_FRAMES: usize = 64;
const BLOCK_LEN: usize = 4 + BLOCK_FRAMES / 2;    // Of one channel.
const MAX_INDEX: i32 = 88;

const STEPS: [i32; MAX_INDEX as usize + 1] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107,
    118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963,
    1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894,
    6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794,
    32767,
];
const INDEX_CHANGES: [i32; 8] = [-1, -1, -1, -1, 2, 4, 6, 8];

/// Each block begins with the first sample and the step index of every channel. The nibbles follow in groups of four
/// bytes, one channel after the other. The last nibble of a channel is not used.
pub fn decode(data: &[u8], channels: usize, out: &mut [u8]) -> Result<(), Refusal> {
    if channels > 2 {
        return Err(Refusal::NotSupported);
    }
    let mut blocks = data.chunks_exact(BLOCK_LEN * channels);
    for part in out.chunks_mut(BLOCK_FRAMES * channels * 2) {
        let block = blocks.next().ok_or(Refusal::Corrupt)?;
        let (heads, nibbles) = block.split_at(4 * channels);
        for channel in 0..channels {
            let head = &heads[4 * channel..];
            let mut sample = i32::from(i16::from_le_bytes([head[0], head[1]]));
            let mut index = i32::from(head[2]).min(MAX_INDEX);
            for (i, frame) in part.chunks_exact_mut(2 * channels).enumerate() {
                frame[2 * channel..][..2].copy_from_slice(&(sample as i16).to_le_bytes());
                let byte = nibbles[(i / 8 * channels + channel) * 4 + i % 8 / 2];
                let nibble = if i % 2 == 0 { byte & 15 } else { byte >> 4 };
                sample = next(sample, nibble, STEPS[index as usize]);
                index = (index + INDEX_CHANGES[usize::from(nibble & 7)]).clamp(0, MAX_INDEX);
            }
        }
    }
    Ok(())
}

fn next(sample: i32, nibble: u8, step: i32) -> i32 {
    let mut change = step >> 3;
    if nibble & 1 != 0 {
        change += step >> 2;
    }
    if nibble & 2 != 0 {
        change += step >> 1;
    }
    if nibble & 4 != 0 {
        change += step;
    }
    let next = if nibble & 8 != 0 { sample - change } else { sample + change };
    next.clamp(i32::from(i16::MIN), i32::from(i16::MAX))
}
