# Exact 2a5aac consolidated qualification — interim review / performance HOLD

Candidate `2a5aac46b2966266048da60877dfd1a178c0fc09`, native0.4.1, npm0.4.2; this evidence branch is **not** the release candidate. Published GigaChess0.6.1 (checksum `5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f`, VCS51922bc) exact root + wasm locks. Local146/146, strict source/notice/identity checks. No production source/pin change in this evidence branch.

## Completed checked-output and position gates (exact candidate)

[Checked export/adapter52544307793](https://github.com/forceply/pgnvault/actions/runs/52544307793) all2 green, independent raw 480 observations plus24 allocation records; exact output SHA, game count, plies, bytes across arms, repeats and architectures. Baseline published0.4.0/Giga0.6.0 versus actual candidate0.4.1/Giga0.6.1; consumer is actual prior public PlyByte-core source in a benchmark-only projected workspace, no app migration, exact nominal Giga identity each arm.

| Lane | x64 baseline → candidate ms (paired speedup) | ARM64 baseline → candidate ms (paired speedup) |
|---|---:|---:|
| Real25k document | 183.518 → 140.901 (1.291x) | 131.488 → 101.063 (1.301x) |
| Real25k movetext | 145.338 → 123.653 (1.160x) | 103.648 → 87.029 (1.190x) |
| Real25k parse | 250.875 → 247.788 (1.024x) | 196.911 → 195.315 (1.007x) |
| Real25k actual core adapter write | 193.379 → 147.315 (1.319x) | 132.197 → 102.100 (1.295x) |
| Real25k actual core adapter parse/write | 365.658 → 322.871 (1.131x) | 315.606 → 273.942 (1.152x) |
| Authored rich document | 6.638 → 6.036 (1.128x) | 4.052 → 2.850 (1.420x) |
| Authored rich movetext | 6.130 → 5.523 (1.096x) | 2.659 → 2.274 (1.171x) |
| Authored rich parse | 15.886 → 15.761 (1.005x) | 11.931 → 11.680 (1.010x) |
| Authored rich adapter write | 6.622 → 5.804 (1.155x) | 4.009 → 2.832 (1.416x) |
| Authored rich adapter parse/write | 13.599 → 12.669 (1.075x) | 13.362 → 11.486 (1.162x) |

Document allocations are exact across both hosts: real25k 827,377 → 77,741, requested bytes145,347,579 →102,693,334; rich54,014 →10,014, bytes11,904,343 →8,263,343. Movetext/parse allocation counts unchanged. RSS variation small (<0.4%). Full raw ratios and CIs independently reconciled; output identity exact.

[Narrow query projection52544307638](https://github.com/forceply/pgnvault/actions/runs/52544307638) 4/4, 96 process observations ×7 lanes. Independent FNV digest recalculation from complete returned Debug bytes, matching historical accepted position-only output on every tier and architecture. Position count x64/ARM100k 220.420→209.847ms /216.542→207.722; 1M2884.504→2819.030 /2222.704→2128.168. Paired speedups1.052/1.043 and1.022/1.045; page similar. All opening/metadata/admission guards practically near-neutral, worst unchanged p95 +1.27%; RSS flat. No universal opening speed claim.

## Ordinary writer guard — disclose x64 source regression

[Writer guard52544307756](https://github.com/forceply/pgnvault/actions/runs/52544307756) 2/2 successful execution, raw256 observations and exact output all arms/architectures. Game lanes x64/ARM real58.890→48.031ms /70.597→53.004; authored26.363→21.942 /23.671→17.125. ARM source +1.14/+1.51% paired, p95≤+1.45%. **x64 source real204.094→214.350ms, paired+5.01%/p95+13.21%; authored61.185→65.812ms, paired+7.84%/p95+11.20%.** All four paired block ratios ≥1, authored varied+0.4%–15%. New x64 host AMD EPYC9V45, prior optimized header guard Intel Xeon8370C. No causality or waiver assumed. One explicitly dedicated five-arm diagnostic compares actual published baseline, identical A/A, Giga-only, combined-old Giga and exact combined-published Giga; no candidate/runtime edits. Ordinary source bytes same as previous guard. RSS flat.

## Broad official guard (historical baseline kept separate)

[52544307613](https://github.com/forceply/pgnvault/actions/runs/52544307613) 100k both architectures competitive12/12 each. Historical old-baseline guard x64 10/12, ARM11/12. Failures: x64 compact B96 1w p95 wall/internal +5.03/+5.88%, medians +5.33/+6.09%; x64 compact B96 parallel p95+7.50/+9.34%, medians+3.99/+4.69%; ARM compact B96 1w p95+5.40/+6.06%, medians+5.86/+6.47%. RSS essentially unchanged. Earlier qualification had historical x64 compact exceptions; no new owner waiver assumed. Targeted direct current-vs-released compact diagnostics will separate cumulative historical comparison from current Giga/consolidation effect. ARM1M competitive10/12 (two historical P0 pure-skip losses), independent canonical/driver export reparses zero errors and exact native digest. x641M pending at interim receipt.

## Package & browser gates

[Rehearsal52544324816](https://github.com/forceply/pgnvault/actions/runs/52544324816) actual job162569973914 green and publish skipped; exact hosted archive bytes match clean local detached packaging: core118120 bytes `eead62be2d818474542d0c86118c09c04bcac3e20fcd31df858c07d11d10998a`; driver103323 bytes `a1dca9230f1374e5a11c6c2b6c3bae649837697a39dd40e94a9ee9471ab037fe`; facade15028 bytes `0bed4ff62af3a0117c7fa5d99e603f692659e50c3696396fd46c043e7afb2dd1`. All VCS2a5aac, no dirty, license/notices, testkit excluded. Four clean extracted external consumer receipts (1.88 core/default facade, 1.89 driver and latest1.97 driver) pass both local and hosted, no duplicate identities, Giga0.6.1. New header-only and semicolon/legacy APIs exercised by driver consumer. No registry publication.

[WASM52544307522](https://github.com/forceply/pgnvault/actions/runs/52544307522) actual success, exact archive `fba34d277b47bf405eb75ef212652b0b54f20eb64e614f75545dadd5c4728ca2`, raw WASM `38fde845f7b14147146b1d65fdb4e4f2e2eacb5c9f80af3de93aff40dbc1621a` (2045823 bytes / gzip372532). Node9/9 incl explicit closing-brace semantic roundtrip; exact packed Chromium136/WebKit18.4 native/cross-realm/semicolon and offline after one local WASM request true. Browser binding not published. Native CI52544307558 four actual jobs success, macOS pending at interim.

Performance hold pending final broad/Mac and controlled causal interpretation. No release authorization or scope waiver.

Broad final 4/4 completed successfully. x64 1M competitive10/12, historical P0 file/resident ratios0.7303/0.7641; canonical oracle reparse1,000,000 records/67,507,026 plies, semantic digest13812482564126984394, zero errors; driver-export reparse1,000,001 records/67,507,027 plies, digest11294193017260606265, zero errors, matches ARM. Overall44/48 competitive, historical 100k baseline p95/RSS guards21/24. Native macOS first job162569905239 canceled before any step after 35 minutes of runner allocation; failed-only retry requested on exact same SHA. Controlled causal workflow may now run; no release or waiver.
