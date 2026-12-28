## Why
A valid Uint8Array from another JavaScript realm, including mixed-realm TextEncoder output in DOM-hosted Node tests, was rejected by the published 0.4.0 browser wrapper. The native interpreter is unaffected.

## What Changes
- Admit intrinsically branded Uint8Array values from any realm; reject other views and spoofed tags.
- Qualify the binding-only patch 0.4.1 against unchanged native 0.4.0, recording nativeVersion in the npm manifest and verifying exact native release checksums before publication.
