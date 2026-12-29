#!/usr/bin/env python3
"""For the 0.4.1 release comparison, admit only local version bumps and GigaChess 0.6.1."""
import json, pathlib, sys, tomllib
expected = '5f9ff3718e0c56f3d515cf0902da08e223bf465470cbab7373160b65adad9e7f'
base = tomllib.loads(pathlib.Path(sys.argv[1]).read_text())['package']
new = tomllib.loads(pathlib.Path(sys.argv[2]).read_text())['package']
for p in base:
    if p['name'] == 'gigachess':
        assert p['version'] == '0.6.0' and p['source'].startswith('registry+')
        p['version'] = '0.6.1'; p['checksum'] = expected
    elif not p.get('source') and p['name'] in {'pgnvault', 'pgnvault-core', 'pgnvault-driver', 'pgnvault-testkit'}:
        assert p['version'] == '0.4.0'; p['version'] = '0.4.1'
assert base == new, 'Unadmitted lockfile changes or duplicate nominal identities'
print(json.dumps({'baseline':'published 0.4.0/GigaChess 0.6.0','candidate':'PgnVault 0.4.1/GigaChess 0.6.1','gigachess_sha256':expected,'all_other_dependencies_unchanged':True}))
