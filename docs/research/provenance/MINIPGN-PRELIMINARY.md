# minipgn — preliminary source eligibility screen

Candidate: https://github.com/churchianity/minipgn/tree/aee93c2a915abb5446178aba3a3ee338b5196336

Exact commit aee93c2a915abb5446178aba3a3ee338b5196336; tree af941cea913b453c23c910df7cdc01e60b24464a.

Root LICENSE: MIT, copyright 2026 Nick Hayashi. Git blob 60677eaea33371041ae57640c14194b5312fe0db, SHA-256 a2097e7856f9ec235ab5807888c39fd3a274abc34dd7a8306406c9c0f26c1e33. Header mpgn.h includes its own MIT notice with same copyright holder. Header blob 68dba0fd71d693f6591165dc4c8e057946b481c8, SHA-256 95e96a05463c30d7326d6594ce730a6c6942a9d9c576645cc1d2aece14908982 (38,050 bytes). Tree has .gitignore, LICENSE, README.md, mpgn.h, mpgn_test.c; no vendored implementation subtree. Header history through selected commit contains two commits: 457b070efdc09c04065a557cf728d69a5ee2def8 (initial, 2025-11-23), 06c0277311a0bdc49067f85c399274811c97c8cd (C linkage, 2025-12-18). No explicit copied/derived notices identified by preliminary notice scan besides own MIT notice. Documentation refers to public PGN format specification and optional formatting dependency suggestions; no extra dependency introduced by lab adapter.

This is metadata/notice/history screening, NOT independent authorship/ancestry or legal clearance. A short public history cannot prove originality. Before reuse: independent review of exact source path and history, actual dependency/license inventory, third-party origin checks, and preservation of both license/copyright notices plus port attribution. No implementation code copied into PgnVault. Candidate remains eligible for further consideration only.

Performance gate: two separate six-job corpus sweeps show competitive full lexical counts; ARM64 beats released pgn-reader in both sweeps, x64 trails. Equal seven-statistic workload and independent counter oracle submitted in run 49433660723. Need exact events, SAN, tag escaping, long comments, nested variations, malformed input/continuation, FEN/Chess960, encoding, streaming/chunk boundaries, and independent review. A C-to-Rust port may change performance materially; no claim of port throughput or final foundation selection.
