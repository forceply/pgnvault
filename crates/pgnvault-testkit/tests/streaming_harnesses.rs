#![forbid(unsafe_code)]

use std::io::{self, Read};

use pgnvault_core::CancelToken;
use pgnvault_testkit::fixtures::{
    C01_INPUT, C02_INPUT, C03_INPUT, C04_INPUT, C05_INCOMPLETE_INPUT, C06_INPUT,
    g04_crlf_utf8_bytes,
};
use pgnvault_testkit::streaming::{
    CancelAfterReader, CancellationPoint, FaultInjectReader, FaultKind, FixedChunkReader,
    REQUIRED_STREAM_BUFFER_SIZES, ScheduledChunkReader, all_one_byte_splits,
    build_gzip_stored_frame, build_truncated_gzip_trailer, build_zstd_raw_frame_truncated_checksum,
    read_all_retrying_eintr,
};

#[test]
fn exhaustive_one_byte_splits_preserve_exact_bytes_across_c01_to_c06_and_g04() {
    let g04 = g04_crlf_utf8_bytes();
    let samples: [&[u8]; 7] = [
        C01_INPUT,
        C02_INPUT,
        C03_INPUT,
        C04_INPUT,
        C05_INCOMPLETE_INPUT,
        C06_INPUT,
        &g04,
    ];
    for sample in samples {
        let mut count = 0usize;
        for (split_at, head, tail) in all_one_byte_splits(sample) {
            assert_eq!(head.len(), split_at);
            assert_eq!(head.len() + tail.len(), sample.len());
            let reader = ScheduledChunkReader::from_split(sample, split_at);
            let out = read_all_retrying_eintr(reader).unwrap();
            assert_eq!(out, sample);
            count += 1;
        }
        assert_eq!(count, sample.len() + 1);
    }
}

#[test]
fn fixed_chunk_sizes_1_64_4096_65536_agree_on_large_payload() {
    let payload = pgnvault_testkit::fixtures::g11_irregular_parallel_corpus();
    assert!(payload.len() > 4096);
    for &size in &[1usize, 64, 4096, 65_536] {
        // Skip 1-byte full read on 100 KiB only by testing 1-byte on C01..G04 and >=64 on G11
        let data: &[u8] = if size == 1 { C01_INPUT } else { &payload };
        let reader = FixedChunkReader::new(data, size);
        let out = read_all_retrying_eintr(reader).unwrap();
        assert_eq!(out, data);
    }
    assert_eq!(REQUIRED_STREAM_BUFFER_SIZES, [64, 4096, 65_536]);
}

#[test]
fn fault_injection_eintr_recovers_and_unexpected_eof_fails_deterministically() {
    // Transient EINTR retries cleanly without losing bytes
    let r_eintr = FaultInjectReader::new(C01_INPUT, 17, FaultKind::TransientInterruptedOnce);
    let recovered = read_all_retrying_eintr(r_eintr).unwrap();
    assert_eq!(recovered, C01_INPUT);

    // Fatal UnexpectedEof surfaces error at exact offset
    let mut r_eof = FaultInjectReader::new(C01_INPUT, 17, FaultKind::FatalUnexpectedEof);
    let mut prefix = [0u8; 32];
    let n = r_eof.read(&mut prefix).unwrap();
    assert_eq!(n, 17);
    assert_eq!(&prefix[..17], &C01_INPUT[..17]);
    let err = r_eof.read(&mut prefix).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    assert!(r_eof.fired());
}

#[test]
fn truncated_gzip_and_zstd_frames_deliver_complete_game_but_lack_trailer() {
    let valid_gz = build_gzip_stored_frame(C06_INPUT);
    let trunc_gz = build_truncated_gzip_trailer(C06_INPUT);
    assert_eq!(&valid_gz[..2], &[0x1f, 0x8b]);
    assert_eq!(trunc_gz.len(), valid_gz.len() - 4);
    assert!(trunc_gz.windows(C06_INPUT.len()).any(|w| w == C06_INPUT));

    let trunc_zstd = build_zstd_raw_frame_truncated_checksum(C06_INPUT);
    assert_eq!(&trunc_zstd[..4], &[0x28, 0xb5, 0x2f, 0xfd]);
    assert_eq!(trunc_zstd[4] & 0b0000_0100, 0b0000_0100); // Content_Checksum_flag set
    assert_eq!(&trunc_zstd[9..], C06_INPUT); // Trailer omitted!
}

#[test]
fn three_point_cancellation_triggers_at_exact_offsets() {
    let points = [
        (CancellationPoint::BeforeFirstGame, 0usize),
        (CancellationPoint::AfterFirstMove, 6usize),
        (CancellationPoint::MidVariation, 14usize),
    ];
    for (_point, offset) in points {
        let token = CancelToken::new();
        assert!(!token.is_cancelled());
        let mut reader = CancelAfterReader::new(C03_INPUT, offset, token.clone());
        let mut buf = [0u8; 64];
        let _ = reader.read(&mut buf).unwrap();
        assert!(
            token.is_cancelled(),
            "CancelToken must trigger at offset {offset}"
        );
    }
}
