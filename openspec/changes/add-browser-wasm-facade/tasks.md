## 1. Architecture and API
- [x] Confirm wasm32 build feasibility of existing parser and in-memory interchange.
- [x] Specify portable API, budgets, diagnostics, source ranges and separate package publication.
## 2. Implementation
- [ ] Implement bound structural, tag, lexical and logical APIs and checked serializer via native library.
- [ ] Expose explicit publisher-dialect/fragment capabilities once upstream implementation is integrated.
- [ ] Add shared one-time browser/Node initialization, typed declarations and MIT/third-party notices.
## 3. Qualification
- [ ] Verify native/WASM parity, invalid inputs, byte ranges, annotations, limits and package consumers.
- [ ] Run browser and Node hosted workflows, record compressed size and reproducible cold/warm measurements.
- [ ] Prepare reviewable candidate; no npm publishing without owner authorization.
