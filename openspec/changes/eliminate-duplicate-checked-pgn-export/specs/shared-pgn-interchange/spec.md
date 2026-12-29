## ADDED Requirements

### Requirement: Single checked move admission on successful shared PGN emission
The shared logical PGN exporter SHALL use one authoritative checked GigaChess transition per successful emitted move, preserving full post-move state, exact PGN, variant and analysis null policy, branch-local annotations, cancellation and previous error behavior.

#### Scenario: Equivalent successful document and movetext export
- **WHEN** a representable game containing legal moves, comments, variations or supported special moves is exported
- **THEN** complete document and movetext bytes SHALL match the previous shared writer
- **AND** no additional successful-path legality preflight SHALL be required.

#### Scenario: Invalid move or cancellation
- **WHEN** a move is invalid, null policy rejects it, a variation is malformed or cancellation is signaled
- **THEN** the previous typed error and diagnostic SHALL be preserved
- **AND** no partial game bytes SHALL be written.
