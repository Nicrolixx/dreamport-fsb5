# FSB5 sounds for Dreamports

A [Dreamport module](https://github.com/SomniumSpace/dreamport) with one decoder, `fsb5`. It turns the sound in an FSB5
bank into 16-bit samples. Unity games keep each `AudioClip` in such a bank, inside their `.resource` files, so one module
serves many games. It contains no file of any game.

It takes banks with one sound of these formats, and refuses all others as not supported (-2):

- PCM of 16 bits,
- IMA ADPCM (*ADPCM* in Unity), with one or two channels,
- Vorbis. More than two channels should work, but have not been tested.

## Use it in a world

Name the module on the source of your pattern that selects the `.resource` files:

```
module=<owner>/<repository>@<tag>#<SHA-256 of the release's module.wasm>
```

Then ask for each sound in two steps. The clip's `m_Resource` says where its bank lies: a file, an offset and a size.

```csharp
// 1. How long is the sound? The bank's header says it (68 bytes are enough for version 1 of the format).
files.FetchRange(session, file, offset, 68, header =>
{
    if (!header.Ok) return;
    ulong info = BitConverter.ToUInt64(header.Data, 60);
    int channels = new[] { 1, 2, 6, 8 }[(int)(info >> 5 & 3)];
    int frames = (int)(info >> 34);

    // 2. The samples themselves: 16 bits, little-endian, one channel after the other within each frame.
    int length = frames * channels * 2;
    SomniumGameFiles.Decoders.FetchDecoded(session, file, offset, size, "fsb5", length, r =>
    {
        if (!r.Ok) return;
        var samples = new float[frames * channels];
        for (int i = 0; i < samples.Length; i++) samples[i] = BitConverter.ToInt16(r.Data, i * 2) / 32768f;
        var clip = AudioClip.Create(name, frames, channels, rate, false);    // The clip's m_Frequency.
        clip.SetData(samples, 0);
    });
});
```

- Check `Decoders.Offered(session)` for `fsb5` first: a player may have declined the module.
- `length` must be exact, or the answer is a refusal. The client allows 64 MiB, which is 6 minutes of stereo at 44,100 Hz.
- Should a Vorbis sound end too early, then the rest is silent. Any other damage is a refusal.

## Vorbis setups

An FSB5 bank leaves out the setup packet of a Vorbis sound and names it by its CRC32. The module has the 318 setups that
the free encoder libvorbis makes for 1, 2, 4, 6 and 8 channels, at all its qualities and usual rates.
`tools/make_setups.py` writes them again.

## Build and test

```bash
cargo build --release --target wasm32-unknown-unknown
cargo test --release
node tests/run_wasm.mjs target/wasm32-unknown-unknown/release/dream_module.wasm
```

The tests decode banks made by `tools/make_test_banks.py` from made-up sounds, and compare the result with ffmpeg and
libvorbisfile: PCM is identical, Vorbis within 1 of 32,768 and IMA ADPCM within 13.

## Licence

MIT with the Commons Clause, like the base module (see `LICENSE`). `NOTICE.md` names the free software inside.
