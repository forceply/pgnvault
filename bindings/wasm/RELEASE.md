# npm publication

The browser binding is independently qualified and published after the matching native crates are live. Publication does not retag or republish the native release. The release package has `private:false`; only the explicitly dispatched `browser-wasm-publish.yml` workflow receives the authorized npm credential, and no PR/push/qualification job publishes.

1. Merge the binding only after the same-version native tag and crates.io archives have been verified. The native release tag must be an ancestor of the binding SHA; native runtime files must match that tag.
2. Dispatch `browser-wasm-qualification.yml` on `main` and wait for the exact current commit to pass. Preserve the generated npm archive; never publish an unqualified rebuild.
3. Dispatch `browser-wasm-publish.yml` on `main`, supplying the successful qualification run ID, exact version, and `mode=rehearsal`. Inspect admission and native registry checksums. This never publishes.
4. Configure GitHub Actions secret `NPM_TOKEN` with an authorized npm granular read/write publish token and bypass-2FA permission. For first creation of an unscoped package, the token may require access to all packages; keep token lifetime short, repository exposure narrow, and revoke after registration. Subsequent releases can use a package-scoped token or a separately configured trusted-publisher workflow.
5. Repeat with `mode=publish` and confirmation `publish pgnvault VERSION`, only with release-owner authorization. The workflow verifies successful same-main-SHA qualification, exact artifact integrity, actual native registry archive hashes and tag SHA, then publishes the admitted archive. Existing registry releases cannot be overwritten; exact matching published bytes are treated as success. Registry metadata, SRI, SHA-256, downloaded bytes and a clean npm consumer are verified afterward.

Official npm token instructions: https://docs.npmjs.com/creating-and-viewing-access-tokens/ . Repository secret entry: https://github.com/forceply/pgnvault/settings/secrets/actions/new . Do not send credentials through chat, logs, code or command-line arguments.
