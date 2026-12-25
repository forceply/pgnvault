# Release-lineage identity correction — 2026-12-25

The repository owner authorized correcting 35 commits accidentally authored and
committed under the owner's alternate GitHub identity to the canonical
`itshak` identity before the first publication.

The original lineage, including all historical qualification revisions, is
retained at `archive/pre-attribution-correction-20261225`. Historical CI,
benchmark, clean-room and packaging receipts continue to refer to the exact
original SHAs. They are not relabeled as new receipts.

The [mapping](ATTRIBUTION-REWRITE-MAP-20261225.json) records each of the 54
original commits and its replacement. The independent graph comparison
verified every corresponding Git tree, parent topology, commit message,
author and committer timestamps, and all identities other than the explicit
owner-authorized correction. No runtime source, dependency, workflow, or
benchmark script change occurred in the identity correction. The only
additional changes are the public README, technical reference, emblem and
this documentation.

The previous qualified candidate `48ee6bc8fb1a3b049f3d9c2c826f976442131dd8`
maps to `7bd88402be005a2522d18b621f5321eb9f6c1ce4`. The linked downstream
code pin `e98cada547023eda8551da48f8f7cc7174e6a9f7` maps to
`3575f68e928d11f7d04634c59636d17499249a35`. The new release tip has
the same runtime code and workspace manifests as the previous candidate.
No release tag is created by this correction; same-commit CI, benchmark and
packaging rehearsal remain mandatory for publication under the new identity.
