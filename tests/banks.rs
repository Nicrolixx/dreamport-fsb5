//! Decodes the banks that tools/make_test_banks.py wrote and compares them with what other programs get.

use dream_module::{decode_bank, Bank, Codec, Refusal};
use std::fs;
use std::path::PathBuf;

struct Sample {
    name: String,
    bank: Vec<u8>,
    pcm: Vec<u8>,
}

fn samples() -> Vec<Sample> {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let mut names: Vec<_> = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    names.retain(|path| path.extension().is_some_and(|extension| extension == "fsb"));
    names.sort();
    assert!(names.len() >= 10, "run tools/make_test_banks.py first");
    let read = |path: PathBuf| Sample {
        name: path.file_stem().unwrap().to_string_lossy().into_owned(),
        bank: fs::read(&path).unwrap(),
        pcm: fs::read(path.with_extension("pcm")).unwrap(),
    };
    names.into_iter().map(read).collect()
}

fn decoded(sample: &Sample) -> Vec<u8> {
    let mut out = vec![1; sample.pcm.len()];
    decode_bank(&sample.bank, &mut out).unwrap();
    out
}

fn numbers(pcm: &[u8]) -> impl Iterator<Item = i32> + '_ {
    pcm.chunks_exact(2).map(|bytes| i32::from(i16::from_le_bytes([bytes[0], bytes[1]])))
}

#[test]
fn every_bank_sounds_as_it_should() {
    for sample in samples() {
        let bank = Bank::parse(&sample.bank).unwrap();
        assert_eq!(bank.decoded_len(), sample.pcm.len() as u64, "{}", sample.name);
        let out = decoded(&sample);
        let most = match bank.codec {
            Codec::Pcm16 => 0,
            Codec::Vorbis { .. } => 1,
            Codec::ImaAdpcm => 64,    // ffmpeg rounds every step in another way, which adds up within a block.
        };
        let worst = numbers(&out).zip(numbers(&sample.pcm)).map(|(ours, theirs)| (ours - theirs).abs()).max();
        println!("{}: off by at most {}", sample.name, worst.unwrap());
        assert!(worst.unwrap() <= most, "{}: off by {}", sample.name, worst.unwrap());
        assert!(numbers(&out).any(|number| number.abs() > 5000), "{} is not silent", sample.name);
    }
}

#[test]
fn the_length_must_be_exact() {
    for sample in samples() {
        for len in [0, sample.pcm.len() - 2, sample.pcm.len() + 2] {
            let refusal = decode_bank(&sample.bank, &mut vec![0; len]);
            assert_eq!(refusal, Err(Refusal::BadArguments), "{}", sample.name);
        }
    }
}

#[test]
fn a_bank_that_ends_too_early_is_refused_or_silent_at_the_end() {
    for sample in samples() {
        for len in (0..sample.bank.len()).step_by(97).chain(0..120) {
            let mut out = vec![1; sample.pcm.len()];
            if decode_bank(&sample.bank[..len], &mut out).is_err() {
                continue;
            }
            // What is there sounds the same, and the rest is silent.
            let whole = decoded(&sample);
            let same = out.iter().zip(&whole).take_while(|(ours, theirs)| ours == theirs).count();
            assert!(out[same..].iter().all(|&byte| byte == 0), "{} cut at {len}", sample.name);
        }
    }
}

#[test]
fn damaged_banks_do_no_harm() {
    let mut state = 1u32;
    let mut random = move |below: usize| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as usize % below
    };
    for sample in samples() {
        for _ in 0..200 {
            let mut bank = sample.bank.clone();
            for _ in 0..1 + random(4) {
                let place = if random(2) == 0 { random(100) } else { random(bank.len()) };
                bank[place] = random(256) as u8;
            }
            let _ = decode_bank(&bank, &mut vec![0; sample.pcm.len()]);
        }
    }
}

#[test]
fn what_is_not_supported_says_so() {
    let sample = samples().into_iter().find(|sample| sample.name == "vorbis-1-44100-5").unwrap();
    let refusal = |place: usize, value: u8| {
        let mut bank = sample.bank.clone();
        bank[place] = value;
        decode_bank(&bank, &mut vec![0; sample.pcm.len()])
    };
    assert_eq!(refusal(0, b'X'), Err(Refusal::Corrupt), "another file");
    assert_eq!(refusal(4, 2), Err(Refusal::NotSupported), "another version");
    assert_eq!(refusal(8, 2), Err(Refusal::NotSupported), "two sounds");
    assert_eq!(refusal(24, 11), Err(Refusal::NotSupported), "MPEG");
    assert_eq!(refusal(72, !sample.bank[72]), Err(Refusal::NotSupported), "an unknown setup");
}
