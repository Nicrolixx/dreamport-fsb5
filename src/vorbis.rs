use crate::bank::{Bank, Reader};
use crate::{setups, Refusal};
use lewton::audio::{read_audio_packet_generic, PreviousWindowRight};
use lewton::header::{read_header_ident, read_header_setup};
use lewton::samples::InterleavedSamples;

pub fn decode(bank: &Bank, setup: u32, out: &mut [u8]) -> Result<(), Refusal> {
    let setup = setups::find(setup)?;
    let ident = read_header_ident(&identification(bank, setup.block_sizes)).map_err(|_| Refusal::Corrupt)?;
    let sizes = (ident.blocksize_0, ident.blocksize_1);
    let setup = read_header_setup(&setup.packet, ident.audio_channels, sizes).map_err(|_| Refusal::Corrupt)?;

    let mut overlap = PreviousWindowRight::new();
    let mut packets = Reader(bank.data);
    let mut written = 0;
    // Should the packets end too early, then the rest of the sound is silent.
    while written < out.len() {
        let Some(packet) = next_packet(&mut packets) else { break };
        let part: InterleavedSamples<f32> =
            read_audio_packet_generic(&ident, &setup, packet, &mut overlap).map_err(|_| Refusal::Corrupt)?;
        let room = &mut out[written..];
        for (sample, place) in part.samples.iter().zip(room.chunks_exact_mut(2)) {
            // The conversion to i16 stops at the largest and the smallest number.
            place.copy_from_slice(&((sample * 32768.0).round_ties_even() as i16).to_le_bytes());
        }
        written += (part.samples.len() * 2).min(room.len());
    }
    out[written..].fill(0);
    Ok(())
}

/// Each packet comes after its length. The bank may be padded at the end.
fn next_packet<'a>(packets: &mut Reader<'a>) -> Option<&'a [u8]> {
    match packets.u16().ok()? {
        0 | 0xffff => None,
        len => packets.take(usize::from(len)).ok(),
    }
}

/// The first packet of a Vorbis stream, which the bank leaves out as well.
fn identification(bank: &Bank, block_sizes: u8) -> Vec<u8> {
    let mut packet = b"\x01vorbis\0\0\0\0".to_vec();
    packet.push(bank.channels as u8);
    packet.extend(bank.rate.to_le_bytes());
    packet.extend([0; 12]);    // Bit rates: unknown.
    packet.extend([block_sizes, 1]);
    packet
}
