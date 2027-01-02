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
components = ["main"]              # [] = flat repo (no Components line written)
archs = ["amd64"]                  # [] = not architecture-restricted (no Architectures line)
paid = false                       # true = licence-gated; write path requires --allow-paid
packages = ["microsoft-edge-stable"]  # optional: suggested install names (dry-run next steps)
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
- Flat repositories (e.g. Sublime Text `Suites: apt/stable/`, DBeaver `Suites: /`) have
  `components = []`; sources that omit `Architectures` have `archs = []`. `apply` omits the
  corresponding deb822 lines instead of writing empty ones.
- Free official apt repositories are the default content; paid/licence-gated feeds set
  `paid = true` and are never enabled by default.
- Definitions are read from `PANTRY_FEEDS_DIR` if set, otherwise from a `feeds/` directory
  discovered from the working directory/executable, otherwise the copy compiled into the
  binary (`feeds/*.toml`, all committed definitions; `load_embedded` lists every file).

### Committed feeds

| id | uri | suites / components | archs | fingerprint | paid |
|---|---|---|---|---|---|
| `charm` | `https://repo.charm.sh/apt/` | `*` / `*` | all | `ED927B38BE981E53CA09153D03BBF595D4DFD35C` | no |
| `claude-desktop` | `https://downloads.claude.ai/claude-desktop/apt/stable` | `stable` / `main` | `amd64`, `arm64` | `31DDDE24DDFAB679F42D7BD2BAA929FF1A7ECACE` | no |
| `cloudflared` | `https://pkg.cloudflare.com/cloudflared` | `any` / `main` | all | `CC94B39C77AE7342A68B89628A682D308D4E5E73` | no |
| `codelite` | `https://repos.codelite.org/debian/` | `trixie` / `devel` | all | `BFFA7CB78DC3C9A1FDCEAA874BCAF464DA04009B` | no |
| `dbeaver` | `https://dbeaver.io/debs/dbeaver-ce` | `/` / (none) | all | `BDFB19F681514B43875D16FA132C13A8A330F403` | no |
| `docker` | `https://download.docker.com/linux/debian` | `trixie` / `stable` | `amd64`, `arm64` | `9DC858229FC7DD38854AE2D88D81803C0EBFCD88` | no |
| `google-chrome` | `https://dl.google.com/linux/chrome-stable/deb/` | `stable` / `main` | `amd64` | `EB4C1BFD4F042F6DDDCCEC917721F63BD38B4796` | no |
| `microsoft-edge` | `https://packages.microsoft.com/repos/edge` | `stable` / `main` | `amd64` | `BC528686B50D79E339D3721CEB3E94ADBE1229CF` | no |
| `sublime-text` | `https://download.sublimetext.com/` | `apt/stable/` / (none) | all | `1EDDE2CDFC025D17F6DA9EC0ADAE6AD28A8F901A`, `1B64279675A4299DCFC70858CA464A9A222D23D0`, `EBC733B78AAB352DC773BF857FE2FA12CF6E38F2` | no |
| `vscode` | `https://packages.microsoft.com/repos/code` | `stable` / `main` | `amd64` | `BC528686B50D79E339D3721CEB3E94ADBE1229CF` | no |

The two original vendor keys were fetched once into a scratch directory and verified with
`gpg --show-keys --with-fingerprint` (2026-12-18); the Docker key is byte-identical to the
live `/etc/apt/keyrings/docker.asc` on the workstation. Batch 2 (the eight free third-party
sources already configured on the workstation: `google-chrome`, `sublime-text`, `vscode`,
`dbeaver`, `claude-desktop`, `cloudflared`, `charm`, `codelite`) was added on 2026-12-19:
each definition copies the live `/etc/apt/sources.list.d` URI/suites/components/archs and
the vendor key from its live key file, with every primary-key fingerprint verified by
`gpg --show-keys --with-fingerprint`. Binary vendor keys were converted to ASCII-armored
PGP public key blocks for the `key` field (same key bytes). The Sublime keyring ships three
certificates (2017 + 2025); all three fingerprints are declared. `codelite`'s vendor source
has no `Signed-By` and relies on `/etc/apt/trusted.gpg.d/codelite-repo-key.asc`; audit
consults the global trusted keyring for sources without `Signed-By`, matching apt.
Microsoft Edge's vendor indexes for arm64/armhf are empty, so only `amd64` is declared.
`windsurf` was dropped by the operator (renamed to Devin, unused) and has no definition.

### Vendor `.deb` packages that install their own apt source

Some vendor packages (observed: `microsoft-edge-stable`) write their own
`/etc/apt/sources.list.d/<vendor>.sources` + keyring in their post-install script, even
when the package came from a pantry-managed feed. The same repository then appears twice:
pantry's scoped file and the vendor's unmanaged one. After installing a package from a
feed, run `pantry feeds audit` — a duplicate shows as an unmanaged source; if its key
fingerprint matches the declared one, remove the vendor's two files so pantry stays the
owner. (Runs when the deb is installed or reinstalled; a normal `apt update`/upgrade via
pantry does not recreate it.)

## Self-check on every command

A real command (not `--help`/`--version`, not a usage error, not `feeds audit` which prints
the full report) ends with a one-line self-check summary on stderr when there are feed
issues: `pantry: self-check — N feed issue(s); run 'pantry feeds audit'`. The detail and the
removal commands are in `pantry feeds audit`. The checks are:

- **duplicate vendor source** — an unmanaged source carrying a declared feed's key (the
  vendor file a vendor `.deb` installs);
- **pantry cannot manage `<id>`** — `/etc/apt/sources.list.d/pantry-<id>.sources` exists but
  `/etc/apt/keyrings/pantry-<id>.asc` is missing or its fingerprint does not match the
  declared trust anchor;
- **vendor-managed** — the feed is declared and present, but the active source is the
  vendor's own file, not pantry's (migration pending).

Warnings never change the exit code.

## `pantry feeds audit` (read-only)

No root, no writes, no network; exit 0 on a successful report, 1 when the feed
definitions cannot be loaded. It parses
`/etc/apt/sources.list.d/*.sources` (deb822) and `*.list` (one-line), plus
`/etc/apt/sources.list`, and for each declared feed prints:

```
<id>  <state>  <owner file>
```

One line per feed; the definition (`suites`/`components`/`archs`/`uri`) stays in
`feeds/<id>.toml` and is not repeated. `<state>` says who owns the active source file:

- `pantry` — `/etc/apt/sources.list.d/pantry-<id>.sources` (pantry-managed);
- `vendor` — the vendor's own source file (`<owner file>` names it; migration pending);
- `absent` — no source file carries the declared URI (`—`).

Notes are appended only when something is off — `key-mismatch`/`key-absent`, `disabled`,
`duplicate: <file>`, `paid (gated)`; a healthy feed prints the three columns alone.
Example: `microsoft-edge  pantry  pantry-microsoft-edge.sources`.

Key status compares the fingerprints of the keys the matching source references through
`Signed-By` (and `/etc/apt/keyrings/pantry-<id>.asc`) with the declared trust anchors. When
a source has no `Signed-By`, audit consults the global trusted keyring
(`/etc/apt/trusted.gpg` + `/etc/apt/trusted.gpg.d/*.asc|*.gpg`) the same way apt does. After
the declared feeds, every present source with no matching definition is listed as
`unmanaged`; if an unmanaged source carries the **same key** as a declared feed (a vendor
file next to pantry's, e.g. written by a vendor `.deb` install), audit marks it a duplicate
and prints the removal command for the vendor copy:

```
  microsoft-edge.sources — https://packages.microsoft.com/repos/edge-stable
    duplicate of declared feed 'microsoft-edge' (same key) — remove the vendor copy:
    sudo rm -f /etc/apt/sources.list.d/microsoft-edge.sources /usr/share/keyrings/microsoft-edge.gpg
```

(Only keys the source names via `Signed-By` are offered for removal; a key in the global
trusted keyring may be shared, so then only the source file is printed.)

Sample report from the workstation: `docs/feeds-audit-sample.txt` (2026-12-24, after the
vendor-file retirement — all 10 declared feeds pantry-managed; only `debian.sources` and
`mx.sources` unmanaged).


## `pantry feeds apply` / `pantry feeds remove` (write path)

`apply <id> [--dry-run] [--allow-paid]`:

- Refuses an existing **unmanaged** source whose URI matches the feed (for example the
  workstation's vendor-configured `/etc/apt/sources.list.d/docker.sources`) — it reports
  the file and stops rather than duplicating or overwriting it. Only
  `pantry-<id>.sources` is considered pantry-managed for that id. After the `hint:` line it
  prints a ready-to-run removal line per conflict:
  `sudo rm -f '<source file>' '<key>'…` — the key the source names via `Signed-By` is
  included only when no other source file references it; a source authenticated by the
  global trusted keyring offers a keyring file only when all of its keys belong to the
  feed's declared anchors. A conflict in `/etc/apt/sources.list` prints an `edit` line
  instead — pantry never offers to delete that shared file.
- Paid/licence-gated feeds (`paid = true`) require `--allow-paid`; they are never enabled
  by default.
- Writes exactly two files: `/etc/apt/sources.list.d/pantry-<id>.sources` (deb822 `Types`,
  `URIs`, `Suites`, `Components`, `Architectures`, `Signed-By`) and
  `/etc/apt/keyrings/pantry-<id>.asc` (the committed vendor key). `Signed-By` points at
  the scoped key file only — never the global keyring.
- Existing target files are copied to a backup directory with a `MANIFEST.txt` before being
  overwritten (`PANTRY_BACKUP_DIR` overrides the default
  `/var/backups/pantry/feeds-<epoch>-<pid>-<n>`, unique per invocation), and the shell-quoted
  revert command is printed.
- Both files are written to temp files in their target directories (mode 0644) and renamed
  into place only after both temp writes succeed, so a single file is never observed
  half-written. If the second rename fails, the first file is restored from the backup (or
  removed when it did not exist before); the error states whether the previous state was
  restored or no files were changed, and names the backup manifest path when one exists.
- Never runs apt: after writing the two files it prints the next steps — `sudo apt update`,
  `sudo apt install <packages>`, and the short revert line `sudo pantry feeds remove <id>`
  (the backup manifest path is printed separately). The dual-key rotation window is still
  real: a vendor key rotation makes the owner's `apt update` fail closed until the new
  fingerprint is reviewed in `feeds/<id>.toml`.

`remove <id> [--dry-run]`: deletes **only** `pantry-<id>.sources` and `pantry-<id>.asc`
(backing up existing files first, with a manifest and restore command). If a later removal
fails, the files already removed are restored from the backup and the error says so. Other files such as
`docker.sources` or lookalikes stay untouched. It never claims to uninstall dpkg packages —
installed packages remain and simply stop receiving updates.

Both `apply` and `remove` classify a bad id the same way: a malformed id (outside
`[A-Za-z0-9_-]`) is a usage error (exit 2); a well-formed id not in the feed registry is a
lookup miss (exit 1).

`--dry-run` prints the deb822 `.sources` block to be written, the key path with its byte
count and declared fingerprint (the key body is **not** printed), then the next steps:

```
next:
  sudo apt update
  sudo apt install <packages from the feed definition>
revert: sudo pantry feeds remove <id>
```

It writes nothing and never invokes `apt-get`. Sample workstation output:
`docs/feeds-apply-sample.txt`.
