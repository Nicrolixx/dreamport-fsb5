#!/usr/bin/env python3
"""Writes the banks that the tests decode, and the samples that other programs get from the same data.

The sounds are made up here: tones that rise, noise and silence. Needs ffmpeg with libvorbis, and libvorbisfile.
Usage: make_test_banks.py tests/data
"""
import ctypes
import math
import random
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

RATES = [4000, 8000, 11000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 96000]
PCM16, IMA_ADPCM, VORBIS = 2, 7, 15


def sound(channels, rate, frames, seed):
    """Interleaved samples from -32768 to 32767."""
    noise = random.Random(seed)
    samples = []
    for i in range(frames):
        time = i / rate
        for channel in range(channels):
            tone = math.sin(2 * math.pi * (200 + 300 * channel + 2500 * time) * time)
            hiss = noise.uniform(-1, 1) if i % (rate // 5) < rate // 40 else 0
            loud = 0 if 0.10 < time < 0.13 else 0.55
            samples.append(round(32767 * loud * (0.8 * tone + 0.4 * hiss)))
    return samples


def ffmpeg(*arguments, data):
    command = ['ffmpeg', '-hide_banner', '-loglevel', 'error', *arguments]
    return subprocess.run(command, input=data, stdout=subprocess.PIPE, check=True).stdout


def bank(codec, channels, rate, frames, data, chunks=b'', name=b'', version=1):
    bits = (1 if chunks else 0) | (RATES.index(rate) << 1) | ({1: 0, 2: 1}[channels] << 5) | (frames << 34)
    info = struct.pack('<Q', bits) + chunks
    names = struct.pack('<I', 4) + name + b'\0' if name else b''
    data += bytes(-len(data) % 32)
    head = b'FSB5' + struct.pack('<6I', version, 1, len(info), len(names), len(data), codec)
    return head + bytes(32 if version else 36) + info + names + data


def ogg_packets(stream):
    packets, packet, position = [], b'', 0
    while position < len(stream):
        assert stream[position:position + 4] == b'OggS'
        count = stream[position + 26]
        lengths = stream[position + 27:position + 27 + count]
        position += 27 + count
        for length in lengths:
            packet += stream[position:position + length]
            position += length
            if length < 255:
                packets.append(packet)
                packet = b''
    return packets


def decode_ogg(stream):
    """The samples that libvorbisfile gives. ffmpeg would leave out the first ones."""
    library = ctypes.CDLL('libvorbisfile.so.3')
    library.ov_read.restype = ctypes.c_long
    state, buffer = ctypes.create_string_buffer(8192), ctypes.create_string_buffer(4096)
    decoded = b''
    with tempfile.NamedTemporaryFile() as file:
        file.write(stream)
        file.flush()
        assert library.ov_fopen(file.name.encode(), state) == 0
        while (count := library.ov_read(state, buffer, len(buffer), 0, 2, 1, None)) > 0:
            decoded += buffer.raw[:count]
        library.ov_clear(state)
    return decoded


def vorbis(channels, rate, frames, quality, seed):
    raw = struct.pack('<%dh' % (frames * channels), *sound(channels, rate, frames, seed))
    shape = ['-f', 's16le', '-ar', str(rate), '-ac', str(channels)]
    stream = ffmpeg(*shape, '-i', '-', '-c:a', 'libvorbis', '-q:a', str(quality), '-f', 'ogg', '-', data=raw)
    _, _, setup, *packets = ogg_packets(stream)
    data = b''.join(struct.pack('<H', len(packet)) + packet for packet in packets)
    seeks = struct.pack('<II', 0, 0)    # Real banks have a table for seeking here.
    chunk = struct.pack('<I', 11 << 25 | (4 + len(seeks)) << 1) + struct.pack('<I', zlib.crc32(setup)) + seeks
    decoded = decode_ogg(stream)
    assert len(decoded) == len(raw)
    return bank(VORBIS, channels, rate, frames, data, chunk), decoded


def adpcm(channels, rate, frames, seed):
    steps = [7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97,
             107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724,
             796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026,
             4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500,
             20350, 22385, 24623, 27086, 29794, 32767]
    samples = sound(channels, rate, frames, seed)
    samples += [0] * (-len(samples) % (64 * channels))
    index = [0] * channels
    data = b''
    for block in range(0, len(samples), 64 * channels):
        heads, groups = b'', [b''] * channels
        for channel in range(channels):
            own = samples[block + channel:block + 64 * channels:channels]
            value = own[0]
            heads += struct.pack('<hBB', value, index[channel], 0)
            nibbles = []
            for wanted in own[1:] + own[-1:]:
                step, gap = steps[index[channel]], wanted - value
                nibble = min(7, abs(gap) * 4 // step)
                change = step // 8 + sum(step >> 2 - bit for bit in range(3) if nibble >> bit & 1)
                value = max(-32768, min(32767, value - change if gap < 0 else value + change))
                index[channel] = max(0, min(88, index[channel] + [-1, -1, -1, -1, 2, 4, 6, 8][nibble]))
                nibbles.append(nibble | (8 if gap < 0 else 0))
            groups[channel] = bytes(low | high << 4 for low, high in zip(nibbles[::2], nibbles[1::2]))
        data += heads + b''.join(groups[channel][i:i + 4] for i in range(0, 32, 4) for channel in range(channels))
    # A WAV file has the same blocks, but with 65 frames: the last nibble counts.
    size = 36 * channels
    form = struct.pack('<HHIIHHHH', 17, channels, rate, rate * size // 65, size, 4, 2, 65)
    wav = b'WAVEfmt ' + struct.pack('<I', len(form)) + form + b'data' + struct.pack('<I', len(data)) + data
    wav = b'RIFF' + struct.pack('<I', len(wav)) + wav
    decoded = ffmpeg('-i', '-', '-f', 's16le', '-c:a', 'pcm_s16le', '-', data=wav)
    frame = 2 * channels
    blocks = [decoded[i:i + 64 * frame] for i in range(0, len(decoded), 65 * frame)]
    return bank(IMA_ADPCM, channels, rate, frames, data, name=b'tone'), b''.join(blocks)[:frames * frame]


def pcm(channels, rate, frames, seed):
    raw = struct.pack('<%dh' % (frames * channels), *sound(channels, rate, frames, seed))
    return bank(PCM16, channels, rate, frames, raw, version=0), raw


def main():
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    banks = {
        'pcm-stereo': pcm(2, 44100, 3000, 1),
        'adpcm-mono': adpcm(1, 44100, 9001, 2),
        'adpcm-stereo': adpcm(2, 22050, 5000, 3),
    }
    for channels, rate, quality in ((1, 44100, 5), (1, 48000, 1), (2, 44100, 10), (2, 48000, 5), (2, 32000, 0),
                                    (1, 22050, 3), (2, 16000, 4), (1, 8000, 2)):
        name = 'vorbis-%d-%d-%d' % (channels, rate, quality)
        banks[name] = vorbis(channels, rate, rate // 4 + 17, quality, 4)
    for name, (data, decoded) in banks.items():
        (folder / (name + '.fsb')).write_bytes(data)
        (folder / (name + '.pcm')).write_bytes(decoded)
        print(name, len(data), len(decoded))


if __name__ == '__main__':
    main()
