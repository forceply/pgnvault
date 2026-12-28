## 1. Architecture and API
- [x] Confirm wasm32 build feasibility of existing parser and in-memory interchange.
- [x] Specify portable API, budgets, diagnostics, source ranges and separate package publication.
## 2. Implementation
- [x] Implement bound structural, tag, lexical and logical APIs and checked serializer via native library.
- [x] Expose explicit publisher-dialect/fragment capabilities once upstream implementation is integrated.
- [x] Add shared one-time browser/Node initialization, typed declarations and MIT/third-party notices.
## 3. Qualification
- [x] Verify native/WASM parity, invalid inputs, byte ranges, annotations, limits and package consumers.
- [x] Run browser and Node hosted workflows, record compressed size and reproducible cold/warm measurements.
- [x] Prepare reviewable candidate; no npm publishing without owner authorization.
