## ADDED Requirements
### Requirement: Complete PGN record framing
The shared Game PGN writer SHALL emit a blank separator line after the termination line using the selected line ending; successive calls to the same sink form a valid interoperable collection without consumer post-processing.

#### Scenario: Consecutive records in a stream
- **WHEN** a caller writes two annotated games consecutively using LF or CRLF
- **THEN** the result line and next tag section are separated by one blank line and independent compatible PGN readers recover both full games in order without errors.
