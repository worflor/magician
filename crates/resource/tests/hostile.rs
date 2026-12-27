//! Files built to make a reader panic, hang or take memory out of all proportion to their size. Each is small and
//! synthetic. The allocator refuses anything over 256 MiB, which ends the test.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a test that cannot unwrap has failed

use resource::kv3::{self, Value};
use std::time::Instant;

#[global_allocator]
static CAP: fuzz::Capped = fuzz::Capped;

/// A RERL block of `names.len()` records, record `i` naming the text at `names[i]` (from its own field), then `text`.
fn rerl(names: &[i64], text: &[u8]) -> Vec<u8> {
    let mut b = [8u32.to_le_bytes(), (names.len() as u32).to_le_bytes()].concat();
    for (i, n) in names.iter().enumerate() {
        b.extend((i as u64).to_le_bytes());
        b.extend(n.to_le_bytes());
    }
    b.extend_from_slice(text);
    b
}

#[test]
fn a_name_offset_past_the_ends_of_numbers_is_an_error() {
    for off in [i64::MAX, i64::MIN, -1000, 1000] {
        assert!(resource::parse_rerl(&rerl(&[off], b"a\0")).is_err(), "{off}");
    }
}

#[test]
fn records_that_all_name_one_long_text_are_refused() {
    let n = 20_000;
    let names: Vec<i64> = (0..n).map(|i| (8 + n * 16) - (8 + i * 16 + 8)).collect();
    let mut text = vec![b'a'; 20_000];
    text.push(0);
    assert!(resource::parse_rerl(&rerl(&names, &text)).is_err());
}

#[test]
fn blocks_laid_over_one_another_are_refused() {
    // a thousand entries in the table, each the same 100,000 bytes
    let n = 1000;
    let mut b = [0u32.to_le_bytes(), 12u32.to_le_bytes(), 8u32.to_le_bytes(), (n as u32).to_le_bytes()].concat();
    let data = 16 + n * 12;
    for i in 0..n {
        b.extend(b"DATA");
        b.extend(((data - (16 + i * 12 + 4)) as u32).to_le_bytes());
        b.extend(100_000u32.to_le_bytes());
    }
    b.resize(data + 100_000, 0);
    assert!(resource::parse(&b).is_err());
}

#[test]
fn a_reference_list_of_a_size_no_file_has_is_not_asked_for() {
    let mut file = resource::synth(&["materials/a.vmat"]);
    file[24..28].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut most = 0;
    let mut read = |at: u64, n: u64| {
        most = most.max(n);
        file.get(at as usize..at.checked_add(n)? as usize).map(<[u8]>::to_vec)
    };
    assert_eq!(resource::refs_by_range(&mut read), None);
    assert!(most < 1 << 30, "asked for {most} bytes");
}

#[test]
fn an_lz4_block_stops_at_the_size_it_was_to_have() {
    // one literal, then a match whose length runs on for a megabyte: 280 MB of output
    let mut b = vec![0x1f, b'A', 1, 0];
    b.extend(std::iter::repeat_n(255, 1_100_000));
    b.push(0);
    assert!(resource::lz4::decompress(&b, 10).is_err());
    assert!(resource::lz4::decompress(&[0x10, b'a'], usize::MAX).is_err());
}

/// A frame of one raw byte and one compressed block of `sequences` matches of 65,539 bytes each.
fn zstd_bomb(sequences: u16) -> Vec<u8> {
    let header = |last: bool, kind: u32, size: usize| ((size as u32) << 3 | kind << 1 | u32::from(last)).to_le_bytes()[..3].to_vec();
    // no literals; the count of sequences; each table one code: no literals, offset 1, the longest match
    let mut block = vec![0, 128 + (sequences >> 8) as u8, sequences as u8, 0x54, 0, 2, 52];
    // 18 bits of zeros a sequence, and the mark where they end
    let bits = sequences as usize * 18;
    block.extend(std::iter::repeat_n(0, bits / 8));
    block.push(1 << (bits % 8));
    let mut f = vec![0x28, 0xb5, 0x2f, 0xfd, 0, 0];
    f.extend(header(false, 0, 1));
    f.push(b'a');
    f.extend(header(true, 2, block.len()));
    f.extend(block);
    f
}

#[test]
fn a_zstd_block_stops_before_it_passes_its_limit() {
    assert!(resource::zstd::decompress_max(&zstd_bomb(5000), 100).is_err());
    // and with no limit of the caller's, at the 128 KiB a block may hold
    assert!(resource::zstd::decompress(&zstd_bomb(5000)).is_err());
    assert_eq!(resource::zstd::decompress(&zstd_bomb(1)).unwrap().len(), 65_540);
}

#[test]
fn many_blobs_are_read_quickly() {
    let v = Value::Object(vec![("a".into(), Value::Array(vec![Value::Blob(vec![]); 400_000]))]);
    let b = kv3::encode(&v);
    let t = Instant::now();
    assert_eq!(kv3::decode(&b).unwrap(), v);
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
}

#[test]
fn a_long_string_named_thousands_of_times_is_refused() {
    let long = "a".repeat(100_000);
    let v = Value::Object(vec![("a".into(), Value::Array(vec![Value::Str(long.clone()); 4000]))]);
    assert!(kv3::decode(&kv3::encode(&v)).is_err());
    // a few times over is an ordinary document
    let v = Value::Object(vec![("a".into(), Value::Array(vec![Value::Str(long); 40]))]);
    assert_eq!(kv3::decode(&kv3::encode(&v)).unwrap(), v);
}

#[test]
fn many_strings_and_compilers_are_quick() {
    let deps = (0..100_000).map(|i| Value::Object(vec![("m_String".into(), Value::Str(format!("{i} Compiler Version"))), ("m_nFingerprint".into(), Value::Int(i))])).collect();
    let v = Value::Object(vec![("m_SpecialDependencies".into(), Value::Array(deps))]);
    let t = Instant::now();
    let file = resource::synth_with(&[], &[(*b"RED2", kv3::encode(&v))]);
    assert_eq!(resource::compilers(&file).len(), 100_000);
    assert!(t.elapsed().as_secs() < 8, "{:?}", t.elapsed());
}

#[test]
fn a_snapshot_that_names_the_same_bytes_again_and_again_is_refused() {
    let part = |i: usize| {
        Value::Object(vec![("name".into(), Value::Str(format!("a{i}"))), ("data_offset".into(), Value::Int(0)), ("data_size".into(), Value::Int(200_000))])
    };
    let kv = Value::Object(vec![("num_particles".into(), Value::Int(1)), ("attributes".into(), Value::Array((0..2000).map(part).collect()))]);
    let mut snap = 0x8000_0000u32.wrapping_add(200_000).to_le_bytes().to_vec();
    snap.resize(200_004, 0);
    let file = resource::synth_with(&[], &[(*b"DATA", kv3::encode(&kv)), (*b"SNAP", snap)]);
    assert!(resource::snapshot::read(&file).is_err());
}

#[test]
fn an_id3_footer_is_part_of_the_tag() {
    let tag = |version: u8, flags: u8| resource::mp3::start(&[b'I', b'D', b'3', version, 0, flags, 0, 0, 0, 16]);
    assert_eq!((tag(4, 0x10), tag(4, 0), tag(3, 0x10)), (36, 26, 26));
    // the frames behind a tag with a footer are found
    let mut stream = b"ID3\x04\x00\x10\x00\x00\x00\x00".to_vec();
    stream.extend(b"3DI\x04\x00\x10\x00\x00\x00\x00");
    stream.extend(resource::mp3::synth_frame(16, 210, None).repeat(3));
    assert!(resource::mp3::levels(&stream).is_some());
}
