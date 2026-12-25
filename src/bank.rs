use crate::Refusal;

const RATES: [u32; 11] = [4000, 8000, 11000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 96000];

// The kinds of extra data about a sound that matter here.
const CHANNELS: u32 = 1;
const RATE: u32 = 2;
const VORBIS_SETUP: u32 = 11;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Pcm16,
    ImaAdpcm,
    /// The number is the CRC32 of the setup packet, which the bank leaves out.
    Vorbis { setup: u32 },
}

/// An FSB5 bank with one sound.
pub struct Bank<'a> {
    pub codec: Codec,
    pub channels: usize,
    pub rate: u32,
    pub frames: u32,
    pub data: &'a [u8],
}

impl<'a> Bank<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Refusal> {
        let mut head = Reader(bytes);
        if head.take(4)? != b"FSB5" {
            return Err(Refusal::Corrupt);
        }
        let version = head.u32()?;
        let sounds = head.u32()?;
        let info_len = head.u32()? as usize;
        let names_len = head.u32()? as usize;
        let data_len = head.u32()? as usize;
        let codec = head.u32()?;
        head.take(match version {
            0 => 36,
            1 => 32,
            _ => return Err(Refusal::NotSupported),
        })?;
        if sounds != 1 {
            return Err(Refusal::NotSupported);
        }
        let mut info = Reader(head.take(info_len)?);
        head.take(names_len)?;
        let data = &head.0[..data_len.min(head.0.len())];

        let bits = u64::from(info.u32()?) | u64::from(info.u32()?) << 32;
        let mut has_more = bits & 1 != 0;
        let mut rate = RATES.get((bits >> 1 & 15) as usize).copied();
        let mut channels = [1, 2, 6, 8][(bits >> 5 & 3) as usize];
        let start = (bits >> 7 & 0x7ff_ffff) as usize * 32;
        let frames = (bits >> 34) as u32;
        let mut setup = None;
        while has_more {
            let chunk = info.u32()?;
            has_more = chunk & 1 != 0;
            let mut content = Reader(info.take((chunk >> 1 & 0xff_ffff) as usize)?);
            match chunk >> 25 {
                CHANNELS => channels = usize::from(content.take(1)?[0]),
                RATE => rate = Some(content.u32()?),
                VORBIS_SETUP => setup = Some(content.u32()?),
                _ => {}
            }
        }
        if !(1..=8).contains(&channels) {
            return Err(Refusal::NotSupported);
        }
        Ok(Bank {
            codec: match (codec, setup) {
                (2, _) => Codec::Pcm16,
                (7, _) => Codec::ImaAdpcm,
                (15, Some(setup)) => Codec::Vorbis { setup },
                (15, None) => return Err(Refusal::Corrupt),
                _ => return Err(Refusal::NotSupported),
            },
            channels,
            rate: rate.ok_or(Refusal::NotSupported)?,
            frames,
            data: data.get(start..).ok_or(Refusal::Corrupt)?,
        })
    }

    /// How many bytes the sound has once it is decoded.
    pub fn decoded_len(&self) -> u64 {
        u64::from(self.frames) * self.channels as u64 * 2
    }
}

pub(crate) struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, len: usize) -> Result<&'a [u8], Refusal> {
        if len > self.0.len() {
            return Err(Refusal::Corrupt);
        }
        let (taken, rest) = self.0.split_at(len);
        self.0 = rest;
        Ok(taken)
    }

    pub fn u16(&mut self) -> Result<u16, Refusal> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    pub fn u32(&mut self) -> Result<u32, Refusal> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}
