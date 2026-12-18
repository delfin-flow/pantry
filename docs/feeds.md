# feeds — declarative third-party apt sources

`feeds/<id>.toml` is the reviewed feed registry (`docs/plan.md` §5). The definition pins
the vendor repository, the architectures/suites/components pantry may enable, and the
**OpenPGP key fingerprint** (the trust anchor) together with the committed public key
material. Key rotations are human-reviewed PRs; the definition may list old + new
fingerprints during a rotation window.

## Definition schema

```toml
id = "microsoft-edge"              # must match the filename stem; [A-Za-z0-9_-]
name = "Microsoft Edge"            # optional, defaults to id
uri = "https://packages.microsoft.com/repos/edge"
suites = ["stable"]
components = ["main"]
archs = ["amd64"]
paid = false                       # true = licence-gated; write path requires --allow-paid
fingerprints = ["BC528686B50D79E339D3721CEB3E94ADBE1229CF"]  # trust anchor(s)
key = '''
-----BEGIN PGP PUBLIC KEY BLOCK-----
...
-----END PGP PUBLIC KEY BLOCK-----
'''
```

- Every fingerprint listed must be present in the committed `key` material (validated when
  the feed is loaded). `pantry` reads the fingerprint itself (no `gpg` dependency, no
  network): OpenPGP v4 primary-key fingerprint = SHA-1 over `0x99 || len || key packet`.
- Free official apt repositories are the default content; paid/licence-gated feeds set
  `paid = true` and are never enabled by default.
- Definitions are read from `PANTRY_FEEDS_DIR` if set, otherwise from a `feeds/` directory
  discovered from the working directory/executable, otherwise the copy compiled into the
  binary (`feeds/microsoft-edge.toml`, `feeds/docker.toml`).

### Committed feeds

| id | uri | suites / components | archs | fingerprint | paid |
|---|---|---|---|---|---|
| `microsoft-edge` | `https://packages.microsoft.com/repos/edge` | `stable` / `main` | `amd64` | `BC528686B50D79E339D3721CEB3E94ADBE1229CF` | no |
| `docker` | `https://download.docker.com/linux/debian` | `trixie` / `stable` | `amd64`, `arm64` | `9DC858229FC7DD38854AE2D88D81803C0EBFCD88` | no |

The vendor keys were fetched once into a scratch directory and verified with
`gpg --show-keys --with-fingerprint` (2026-12-18); the Docker key is byte-identical to the
live `/etc/apt/keyrings/docker.asc` on the workstation. Microsoft Edge's vendor indexes for
arm64/armhf are empty, so only `amd64` is declared.

## `pantry feeds audit` (read-only)

No root, no writes, no network, exit 0 always. It parses
`/etc/apt/sources.list.d/*.sources` (deb822) and `*.list` (one-line), plus
`/etc/apt/sources.list`, and for each declared feed prints:

```
<id> — declared / present|not present / key-matches|key-mismatch|key-absent / enabled|disabled
```

Key status compares the fingerprints of the keys the matching source references through
`Signed-By` (and `/etc/apt/keyrings/pantry-<id>.asc`) with the declared trust anchors.
After the declared feeds, every present source with no matching definition is listed as
`unmanaged`.

Sample report from the workstation: `docs/feeds-audit-sample.txt` (Docker is present and
matches; Microsoft Edge is declared/absent; 11 other sources are unmanaged).
