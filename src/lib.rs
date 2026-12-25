//! Decodes the sound in an FSB5 bank, as Unity games store their sounds, into 16-bit samples. See README.md for what a
//! world has to do. Made from Somnium's base module, https://github.com/SomniumSpace/dreamport, which describes the ABI.

mod adpcm;
mod bank;
mod setups;
mod vorbis;

pub use bank::{Bank, Codec};

use std::alloc::{alloc, dealloc, Layout};

const ABI_VERSION: u32 = 4;
const ALIGN: usize = 16;
const UNSUPPORTED: i64 = Refusal::NotSupported as i64;
const BAD_ARGUMENTS: i64 = Refusal::BadArguments as i64;

#[no_mangle]
pub extern "C" fn dp_abi() -> u32 {
    ABI_VERSION
}

#[no_mangle]
pub extern "C" fn dp_alloc(len: u32) -> u32 {
    if len == 0 {
        return 0;
    }
    match Layout::from_size_align(len as usize, ALIGN) {
        Ok(layout) => unsafe { alloc(layout) as usize as u32 },
        Err(_) => 0,
    }
}

#[no_mangle]
pub extern "C" fn dp_free(ptr: u32, len: u32) {
    if ptr == 0 || len == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len as usize, ALIGN) {
        unsafe { dealloc(ptr as usize as *mut u8, layout) }
    }
}

#[no_mangle]
pub extern "C" fn dp_decode(name_ptr: u32, name_len: u32, in_ptr: u32, in_len: u32, out_ptr: u32, out_len: u32) -> i64 {
    if (name_ptr == 0 && name_len != 0) || (in_ptr == 0 && in_len != 0) || (out_ptr == 0 && out_len != 0) || out_len > i32::MAX as u32 {
        return BAD_ARGUMENTS;
    }
    let name: &[u8] = if name_len == 0 { &[] } else { unsafe { std::slice::from_raw_parts(name_ptr as usize as *const u8, name_len as usize) } };
    let input: &[u8] = if in_len == 0 { &[] } else { unsafe { std::slice::from_raw_parts(in_ptr as usize as *const u8, in_len as usize) } };
    let output: &mut [u8] = if out_len == 0 { &mut [] } else { unsafe { std::slice::from_raw_parts_mut(out_ptr as usize as *mut u8, out_len as usize) } };
    let wrote = decode(name, input, output);
    if wrote < 0 {
        output.fill(0);
    }
    wrote
}

fn decode(name: &[u8], input: &[u8], output: &mut [u8]) -> i64 {
    if name != b"fsb5" {
        return UNSUPPORTED;
    }
    match decode_bank(input, output) {
        Ok(()) => output.len() as i64,
        Err(refusal) => refusal as i64,
    }
}

/// Why a bank is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Corrupt = -1,
    NotSupported = -2,
    BadArguments = -5,
}

/// Fills `out` with the samples, little-endian, one channel after the other within each frame.
///
/// `out` must be exactly as long as the sound: frames x channels x 2 bytes. After a refusal it may hold anything.
pub fn decode_bank(bytes: &[u8], out: &mut [u8]) -> Result<(), Refusal> {
    let bank = Bank::parse(bytes)?;
    if out.len() as u64 != bank.decoded_len() {
        return Err(Refusal::BadArguments);
    }
    match bank.codec {
        Codec::Pcm16 => out.copy_from_slice(bank.data.get(..out.len()).ok_or(Refusal::Corrupt)?),
        Codec::ImaAdpcm => adpcm::decode(bank.data, bank.channels, out)?,
        Codec::Vorbis { setup } => vorbis::decode(&bank, setup, out)?,
    }
    Ok(())
}

const DESCRIPTION: &[u8] = br#"{"readers":[],"decoders":["fsb5"]}"#;

/// What this module answers, in its own words: the host routes these names to it and keeps no list of its own.
#[no_mangle]
pub extern "C" fn dp_describe() -> i64 {
    DESCRIPTION.len() as i64
}

#[no_mangle]
pub extern "C" fn dp_output() -> u32 {
    DESCRIPTION.as_ptr() as usize as u32
}
