//! Pure self-update helpers: release tag parsing, version comparison, SHA-256 and
//! cargo-managed detection. Network and filesystem effects live in the self-update
//! component/facade.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelfOutcome {
    UpToDate(String),
    Updated {
        from: String,
        to: String,
    },
    /// Dry-run: a pure plan, no network lookup was made.
    Planned {
        current: String,
    },
    Skipped(String),
    Failed(String),
}

impl SelfOutcome {
    pub fn failed(&self) -> bool {
        matches!(self, SelfOutcome::Failed(_))
    }

    pub fn summary(&self) -> String {
        match self {
            SelfOutcome::UpToDate(v) => format!("up to date ({v})"),
            SelfOutcome::Updated { to, .. } => format!("updated to {to}"),
            SelfOutcome::Planned { current } => {
                format!("would check the latest release (dry-run, current v{current})")
            }
            SelfOutcome::Skipped(reason) => format!("skipped ({reason})"),
            SelfOutcome::Failed(reason) => format!("FAILED ({reason})"),
        }
    }
}

/// The tag from a `github.com/<repo>/releases/tag/<tag>` effective URL.
pub fn parse_tag(effective_url: &str) -> Option<String> {
    let tail = effective_url
        .trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()?;
    let rest = tail.strip_prefix('v')?;
    rest.chars()
        .next()
        .filter(|c| c.is_ascii_digit())
        .map(|_| tail.to_string())
}

/// `v1.2.3` → `[1, 2, 3]`; a missing or non-numeric part counts as 0.
pub fn version_parts(version: &str) -> Vec<u64> {
    version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map(|part| part.parse().unwrap_or(0))
        .collect()
}

/// Whether `latest` is a newer release than `current` (numeric component compare).
pub fn is_newer(latest: &str, current: &str) -> bool {
    let a = version_parts(latest);
    let b = version_parts(current);
    for i in 0..a.len().max(b.len()) {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// The release asset for an architecture (`pantry-x86_64-linux`, `pantry-aarch64-linux`).
pub fn asset_name(arch: &str) -> String {
    format!("pantry-{arch}-linux")
}

/// The `cargo install` command that owns the binary when it came from crates.io.
pub fn cargo_install_command() -> String {
    format!("cargo install {} --locked --force", env!("CARGO_PKG_NAME"))
}

/// Whether `exe` lives in a cargo install bin dir (`$CARGO_INSTALL_ROOT/bin`,
/// `$CARGO_HOME/bin` or `~/.cargo/bin`). Pure so it is unit-testable.
pub fn is_cargo_managed(exe: &Path, bin_dirs: &[PathBuf]) -> bool {
    exe.parent()
        .map(|dir| bin_dirs.iter().any(|bin| bin == dir))
        .unwrap_or(false)
}

/// Hex-encoded SHA-256 of `data` (std-only; verified in-process against the `.sha256` asset).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_len.to_be_bytes());

    let (chunks, _) = message.as_chunks::<64>();
    for chunk in chunks {
        let mut w = [0u32; 64];
        let (words, _) = chunk.as_chunks::<4>();
        for (i, word) in words.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for word in h {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

/// The hex digest named by a `.sha256` asset (`<hex>  <file>`).
pub fn parse_checksum(text: &str) -> Option<String> {
    let hex = text.split_whitespace().next()?;
    (hex.len() == 64 && hex.chars().all(|c| c.is_ascii_hexdigit())).then(|| hex.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"hello world"),
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
    }

    #[test]
    fn parses_tag_from_redirect_url() {
        assert_eq!(
            parse_tag("https://github.com/delfin-flow/pantry/releases/tag/v0.4.0\n"),
            Some("v0.4.0".to_string())
        );
        assert_eq!(
            parse_tag("https://github.com/x/y/releases/tag/not-a-tag"),
            None
        );
        assert_eq!(parse_tag(""), None);
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("v0.4.0", "v0.3.9"));
        assert!(is_newer("v0.10.0", "v0.9.9"));
        assert!(is_newer("v1.0.0", "v0.99.99"));
        assert!(!is_newer("v0.3.9", "v0.3.9"));
        assert!(!is_newer("v0.3.8", "v0.3.9"));
        assert!(!is_newer("0.3.9", "0.3.9"));
    }

    #[test]
    fn detects_cargo_managed_exe_paths() {
        let dirs = [PathBuf::from("/home/someone/.cargo/bin")];
        assert!(is_cargo_managed(
            Path::new("/home/someone/.cargo/bin/pantry"),
            &dirs
        ));
        assert!(!is_cargo_managed(
            Path::new("/home/someone/.local/bin/pantry"),
            &dirs
        ));
        assert!(!is_cargo_managed(
            Path::new("/home/someone/.cargo/bin/nested/pantry"),
            &dirs
        ));
        assert!(!is_cargo_managed(Path::new("pantry"), &dirs));
    }

    #[test]
    fn cargo_install_hint_names_the_crate() {
        let cmd = cargo_install_command();
        assert_eq!(
            cmd,
            format!("cargo install {} --locked --force", env!("CARGO_PKG_NAME"))
        );
    }

    #[test]
    fn asset_name_includes_the_architecture() {
        assert_eq!(asset_name("x86_64"), "pantry-x86_64-linux");
        assert_eq!(asset_name("aarch64"), "pantry-aarch64-linux");
    }

    #[test]
    fn parses_checksum_asset() {
        let line = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  pantry-x86_64-linux\n";
        assert_eq!(
            parse_checksum(line),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".to_string())
        );
        assert_eq!(parse_checksum("garbage"), None);
        assert_eq!(parse_checksum(""), None);
    }
}
