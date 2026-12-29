use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use gigachess::Board;
use gigachess::san::san_to_move;
use pgnvault_core::{
    AnnotationIndexMode, CheckedTagPolicy, ChessBaseTagWriter, LANGUAGE_ENGLISH, NativePgnWriter,
};

struct CountingAlloc;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);
static ALLOC_BYTES: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static GLOBAL: CountingAlloc = CountingAlloc;

unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        ALLOC_BYTES.fetch_add(new_size, Ordering::Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[test]
fn hot_path_fused_and_annotated_emission_allocate_zero_bytes_after_warmup() {
    let mut writer = NativePgnWriter::new();
    let mut out = Vec::with_capacity(64 * 1024);

    // Pre-decode a realistic 8-ply game once outside the measured loop.
    let mut b0 = Board::startpos();
    let mut moves = Vec::new();
    for san in ["e4", "e5", "Nf3", "Nc6", "Bb5", "a6", "Ba4", "Nf6"] {
        let mv = san_to_move(&b0, san).unwrap();
        let before = b0;
        b0.play(mv).unwrap();
        moves.push((before, mv, b0));
    }

    let render_plain = |w: &mut NativePgnWriter, out: &mut Vec<u8>, legacy| {
        out.clear();
        w.clear_annotations();
        let mut tags = ChessBaseTagWriter::new(out);
        if legacy {
            tags.try_push_legacy_escaped_tag(b"[Event \"", "Benchmark Open \\ [R1]")
                .unwrap();
        } else {
            tags.try_push_escaped_tag(
                b"[Event \"",
                "Benchmark Open \\ [R1]",
                CheckedTagPolicy::ChessBaseChecked,
            )
            .unwrap();
        }
        tags.push_escaped_tag(b"[Site \"", "Jerusalem");
        tags.push_raw_tag(b"[Date \"", "2026.12.25");
        tags.push_round_tag(3, 1);
        tags.push_player_tag(b"[White \"", Some(("Morphy", "Paul")));
        tags.push_player_tag(b"[Black \"", Some(("Anderssen", "A")));
        tags.push_raw_tag(b"[Result \"", "1-0");
        tags.push_ascii_tag(b"[ECO \"", b"C78");
        tags.push_u32_tag(b"[WhiteElo \"", 2700);
        tags.push_u32_tag(b"[BlackElo \"", 2680);
        tags.finish_tags();
        let mut sink = w.begin_fused_movetext(out);
        for &(ref before, mv, ref after) in &moves {
            sink.on_move_before(before, mv);
            sink.on_move_after(after);
        }
        sink.finish().unwrap();
        NativePgnWriter::finish_result_bytes(out, "1-0");
    };

    let render_annotated = |w: &mut NativePgnWriter, out: &mut Vec<u8>| {
        out.clear();
        {
            let arena = w.clear_annotations();
            arena.push_symbols(0, 0, 1, 0);
            arena.push_eval(2, 25, 16);
            arena.push_time_spent(2, 0, 0, 14, 0);
            arena.push_squares(2, &[2, 28, 3, 36]);
            arena.push_arrows(4, &[4, 28, 44]);
            arena.push_medal(4, 32);
            arena.push_text(4, false, LANGUAGE_ENGLISH, b"Quiet positional squeeze.");
        }
        let mut tags = ChessBaseTagWriter::new(out);
        tags.push_escaped_tag(b"[Event \"", "Annotated Open");
        tags.push_escaped_tag(b"[Site \"", "?");
        tags.push_raw_tag(b"[Date \"", "2026.12.25");
        tags.push_round_tag(1, 0);
        tags.push_player_tag(b"[White \"", Some(("Carlsen", "Magnus")));
        tags.push_player_tag(b"[Black \"", Some(("Caruana", "Fabiano")));
        tags.push_raw_tag(b"[Result \"", "1/2-1/2");
        tags.finish_tags();
        let plies = {
            let mut sink = w.begin_tree_capture();
            for &(ref before, mv, ref after) in &moves {
                sink.on_move_before(before, mv);
                sink.on_move_after(after);
            }
            sink.finish().unwrap()
        };
        w.emit_captured_tree(out, plies, AnnotationIndexMode::StoredOrder)
            .unwrap();
        NativePgnWriter::finish_result_bytes(out, "1/2-1/2");
    };

    // Warm up once
    render_plain(&mut writer, &mut out, false);
    render_annotated(&mut writer, &mut out);

    // Measure 1,000 plain fused games -> MUST be 0 allocations!
    for legacy in [false, true] {
        render_plain(&mut writer, &mut out, legacy);
        let before_allocs = ALLOC_COUNT.load(Ordering::SeqCst);
        let before_bytes = ALLOC_BYTES.load(Ordering::SeqCst);
        for _ in 0..1_000 {
            render_plain(&mut writer, &mut out, legacy);
        }
        let plain_allocs = ALLOC_COUNT.load(Ordering::SeqCst) - before_allocs;
        let plain_bytes = ALLOC_BYTES.load(Ordering::SeqCst) - before_bytes;
        assert_eq!(
            plain_allocs, 0,
            "plain fused hot path allocated {plain_allocs} times ({plain_bytes} bytes)"
        );
    }

    // Measure 1,000 annotated games -> MUST be 0 allocations!
    let before_allocs = ALLOC_COUNT.load(Ordering::SeqCst);
    let before_bytes = ALLOC_BYTES.load(Ordering::SeqCst);
    for _ in 0..1_000 {
        render_annotated(&mut writer, &mut out);
    }
    let ann_allocs = ALLOC_COUNT.load(Ordering::SeqCst) - before_allocs;
    let ann_bytes = ALLOC_BYTES.load(Ordering::SeqCst) - before_bytes;
    assert_eq!(
        ann_allocs, 0,
        "annotated hot path allocated {ann_allocs} times ({ann_bytes} bytes)"
    );

    // High-water capacity stays tiny and bounded
    assert!(
        writer.capacity() < 64 * 1024,
        "unexpected writer capacity: {}",
        writer.capacity()
    );
}
