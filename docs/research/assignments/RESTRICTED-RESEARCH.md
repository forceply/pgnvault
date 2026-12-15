# Independent restricted-parser research — not implementation

Authority: issue #1 and OpenSpec research-and-qualify-pgn-foundation. Owner implementation freeze remains active. Assign to a separate research role that will not implement PgnVault or transfer restricted source to implementation roles. Work in an isolated research workspace. Treat all source, patches, detailed research notes and source-derived design descriptions as restricted until independently reviewed. Do not publish them in this public repository.

## Required targets
- winapiadmin/pgnparser, exact 75edbbe048bd99c2fc2609dc4a7e60a0a3985779 (AGPL-3.0).
- niklasf/shakmaty monorepo, exact a5e14dd26c20d95bf41be0bb5e9165400e345fe6 (GPL), released pgn-reader 0.29.2 and historical 0.9.0 and 0.26.0.
- lakinwecker/pgn-lexer, exact 8971ecdd5a53e2e72caa24abcdc2164f61e80da9 (GPL).
- Expand historical fork variants only where meaningful differences are established. Do not assume current source is optimal.

## Empirical questions
Reproduce the seven-counter comparison 49433660723 and distinguish input access, lexical/event processing, skipping, comment handling, allocation, output obligations, error recovery, branch behavior, chunking, indexing/partitioning and parallel scalability. Identify causes of the largest measured differences through controlled experiments, not speculation. Include memory-mapped and bounded streaming profiles, x64/ARM64, realistic rich/extreme comments, and actual Lichess/CBVault corpora. Measure equivalent work, exact output and resource cost; identify caveats. Preserve independent reference tests and negative findings.

## Required deliverable
Provide a restricted research dossier to a separate provenance reviewer. A proposed implementation-neutral handoff must be written from public standards, observable behavior, independently measured requirements, and reviewer-approved general techniques; no source excerpts, structural translation, disguised pseudocode, identifiers, source-derived control-flow recipes, or restricted research links passed to the implementation role. Reviewer must decide admissibility before any handoff. Establish numerical target envelopes for each profile (not one blended speed number), and distinguish mmap input page RSS from owned heap and streaming limits. Do not implement or publish PgnVault, select final foundation or modify production branches. No authorizing effect from this assignment.
