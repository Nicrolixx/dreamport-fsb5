#!/usr/bin/env python3
"""Writes src/setups.bin: every setup packet that libvorbis makes, by its CRC32.

An FSB5 bank leaves out the setup packet of its Vorbis sound and names it by the CRC32 of its bytes. The packets come
from the standard settings of the free encoder, so they can be made again. Needs the libraries libvorbis, libvorbisenc
and libogg. Usage: make_setups.py src/setups.bin

The setups have most of their codebooks in common, so each codebook is stored once. All numbers are little-endian:
  u16 number of codebooks, then for each: u16 length in bits, its bits (the lowest bit of a byte comes first)
  u16 number of setups, then for each: u32 CRC32, u8 block sizes as in the identification packet, u8 number of
  codebooks, u16 for each of them, u16 length of the rest in bits, its bits
"""
import ctypes
import struct
import sys
import zlib

vorbis = ctypes.CDLL('libvorbis.so.0')
encoder = ctypes.CDLL('libvorbisenc.so.2')

RATES = (4000, 8000, 11000, 11025, 16000, 22050, 24000, 32000, 44100, 48000, 96000)
CHANNELS = (1, 2, 4, 6, 8)


class Packet(ctypes.Structure):
    _fields_ = [('data', ctypes.POINTER(ctypes.c_ubyte)), ('size', ctypes.c_long), ('first', ctypes.c_long),
                ('last', ctypes.c_long), ('position', ctypes.c_int64), ('number', ctypes.c_int64)]

    def read(self):
        return ctypes.string_at(self.data, self.size)


def encoder_headers(channels, rate, quality):
    """The identification and the setup packet, or None when the encoder does not take these settings."""
    info, state, comment = (ctypes.create_string_buffer(size) for size in (256, 1024, 256))
    vorbis.vorbis_info_init(info)
    try:
        if encoder.vorbis_encode_init_vbr(info, ctypes.c_long(channels), ctypes.c_long(rate), ctypes.c_float(quality)):
            return None
        vorbis.vorbis_analysis_init(state, info)
        vorbis.vorbis_comment_init(comment)
        packets = [Packet() for _ in range(3)]
        vorbis.vorbis_analysis_headerout(state, comment, *(ctypes.byref(packet) for packet in packets))
        headers = packets[0].read(), packets[2].read()
        vorbis.vorbis_dsp_clear(state)
        vorbis.vorbis_comment_clear(comment)
        return headers
    finally:
        vorbis.vorbis_info_clear(info)


class Bits:
    """Reads a packet bit by bit, the lowest bit of a byte first."""

    def __init__(self, data):
        self.value = int.from_bytes(data, 'little')
        self.position = 0

    def read(self, count):
        value = self.value >> self.position & (1 << count) - 1
        self.position += count
        return value


def skip_codebook(bits):
    """Moves past one codebook: section 3.2.1 of the Vorbis I specification."""
    assert bits.read(24) == 0x564342
    dimensions, entries = bits.read(16), bits.read(24)
    if bits.read(1):    # The lengths are in rising order.
        bits.read(5)
        entry = 0
        while entry < entries:
            entry += bits.read((entries - entry).bit_length())
    else:
        is_sparse = bits.read(1)
        for _ in range(entries):
            if not is_sparse or bits.read(1):
                bits.read(5)
    lookup = bits.read(4)
    if lookup == 0:
        return
    bits.read(32 + 32)
    width = bits.read(4) + 1
    bits.read(1)
    if lookup == 1:
        values = int(entries ** (1 / dimensions)) + 1
        while values ** dimensions > entries:
            values -= 1
    else:
        values = entries * dimensions
    bits.read(width * values)


def split(packet):
    """The codebooks and the rest of a setup packet, each as (length in bits, value)."""
    assert packet[:7] == b'\x05vorbis'
    bits = Bits(packet[7:])
    books = []
    for _ in range(bits.read(8) + 1):
        start = bits.position
        skip_codebook(bits)
        length = bits.position - start
        books.append((length, bits.value >> start & (1 << length) - 1))
    length = (len(packet) - 7) * 8 - bits.position
    return books, (length, bits.value >> bits.position)


def pack(piece):
    length, value = piece
    return struct.pack('<H', length) + value.to_bytes((length + 7) // 8, 'little')


def main():
    setups = {}
    for channels in CHANNELS:
        for rate in RATES:
            for step in range(-10, 101):
                headers = encoder_headers(channels, rate, step / 100)
                if headers is None:
                    continue
                identification, setup = headers
                known = setups.setdefault(zlib.crc32(setup), (identification[28], setup))
                assert known == (identification[28], setup)
    books = {}
    entries = b''
    for crc, (block_sizes, setup) in sorted(setups.items()):
        own, rest = split(setup)
        numbers = [books.setdefault(book, len(books)) for book in own]
        entries += struct.pack('<IBB%dH' % len(numbers), crc, block_sizes, len(numbers), *numbers) + pack(rest)
    data = struct.pack('<H', len(books)) + b''.join(pack(book) for book in books)
    data += struct.pack('<H', len(setups)) + entries
    with open(sys.argv[1], 'wb') as file:
        file.write(data)
    print(len(setups), 'setups with', len(books), 'codebooks in', len(data), 'bytes')


if __name__ == '__main__':
    main()
