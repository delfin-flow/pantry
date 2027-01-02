//! Minimal, read-only OpenPGP public-key fingerprint reader.
//!
//! Supports ASCII-armored and binary public key files (keyrings with several
//! certificates), version 4 public-key packets, and no external tooling
//! (`gpg` is not needed). Only the primary-key fingerprint is computed; this
//! is the trust anchor pantry compares against `feeds/<id>.toml`.

/// Compute the OpenPGP v4 primary-key fingerprints found in `data`.
/// Returns uppercase, 40-hex-character fingerprints in file order (deduplicated).
pub fn fingerprints(data: &[u8]) -> Result<Vec<String>, String> {
    let blocks = if is_armored(data) {
        decode_armored(data)?
    } else {
        vec![data.to_vec()]
    };

    let mut out = Vec::new();
    for block in &blocks {
        for fingerprint in packet_fingerprints(block)? {
            if !out.contains(&fingerprint) {
                out.push(fingerprint);
            }
        }
    }
    if out.is_empty() {
        return Err("no public key packet found".into());
    }
    Ok(out)
}

fn is_armored(data: &[u8]) -> bool {
    String::from_utf8_lossy(data).contains("-----BEGIN PGP PUBLIC KEY BLOCK-----")
}

fn decode_armored(data: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    const BEGIN: &str = "-----BEGIN PGP PUBLIC KEY BLOCK-----";
    const END: &str = "-----END PGP PUBLIC KEY BLOCK-----";

    let text = String::from_utf8_lossy(data);
    let mut blocks = Vec::new();
    let mut state = 0u8; // 0 outside, 1 headers, 2 body
    let mut body = String::new();

    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        let trimmed = line.trim();
        if line.trim_start().starts_with(BEGIN) {
            state = 1;
            body.clear();
            continue;
        }
        if line.trim_start().starts_with(END) {
            if state == 2 {
                blocks.push(base64_decode(&body)?);
            }
            state = 0;
            body.clear();
            continue;
        }
        match state {
            1 => {
                if line.trim().is_empty() {
                    state = 2;
                }
            }
            2 => {
                if trimmed.is_empty() || trimmed.starts_with('=') {
                    // blank separators and the armor CRC24 line
                    continue;
                }
                body.push_str(trimmed);
            }
            _ => {}
        }
    }

    if blocks.is_empty() {
        return Err("no armored PGP public key block".into());
    }
    Ok(blocks)
}

fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let bytes: Vec<u8> = input
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if !bytes.len().is_multiple_of(4) {
        return Err("invalid base64 length".into());
    }

    let mut out = Vec::new();
    for (index, chunk) in bytes.chunks(4).enumerate() {
        let is_last = (index + 1) * 4 == bytes.len();
        let mut values = [0u32; 4];
        let mut padding = 0usize;
        for (position, &byte) in chunk.iter().enumerate() {
            if byte == b'=' {
                if !is_last || position < 2 {
                    return Err("invalid base64 padding".into());
                }
                padding += 1;
                continue;
            }
            if padding > 0 {
                return Err("invalid base64 padding".into());
            }
            values[position] = match byte {
                b'A'..=b'Z' => (byte - b'A') as u32,
                b'a'..=b'z' => (byte - b'a' + 26) as u32,
                b'0'..=b'9' => (byte - b'0' + 52) as u32,
                b'+' => 62,
                b'/' => 63,
                _ => return Err(format!("invalid base64 character '{}'", byte as char)),
            };
        }

        let quantum = (values[0] << 18) | (values[1] << 12) | (values[2] << 6) | values[3];
        match padding {
            0 => {
                out.push(((quantum >> 16) & 0xff) as u8);
                out.push(((quantum >> 8) & 0xff) as u8);
                out.push((quantum & 0xff) as u8);
            }
            1 => {
                if values[2] & 0x03 != 0 {
                    return Err("non-zero base64 trailing bits".into());
                }
                out.push(((quantum >> 16) & 0xff) as u8);
                out.push(((quantum >> 8) & 0xff) as u8);
            }
            2 => {
                if values[1] & 0x0f != 0 {
                    return Err("non-zero base64 trailing bits".into());
                }
                out.push(((quantum >> 16) & 0xff) as u8);
            }
            _ => return Err("invalid base64 padding".into()),
        }
    }
    Ok(out)
}

fn packet_fingerprints(data: &[u8]) -> Result<Vec<String>, String> {
    let mut pos = 0usize;
    let mut out = Vec::new();

    while pos < data.len() {
        let header = data[pos];
        if header & 0x80 == 0 {
            return Err("invalid OpenPGP packet header".into());
        }
        pos += 1;

        let (tag, len) = if header & 0x40 != 0 {
            let tag = header & 0x3f;
            if pos >= data.len() {
                return Err("truncated OpenPGP packet".into());
            }
            let b0 = data[pos];
            pos += 1;
            let len = if b0 < 192 {
                b0 as usize
            } else if b0 <= 223 {
                if pos >= data.len() {
                    return Err("truncated OpenPGP packet length".into());
                }
                let b1 = data[pos] as usize;
                pos += 1;
                ((b0 as usize - 192) << 8) + b1 + 192
            } else if b0 == 255 {
                if pos + 4 > data.len() {
                    return Err("truncated OpenPGP packet length".into());
                }
                let n = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
                    as usize;
                pos += 4;
                n
            } else {
                return Err("partial OpenPGP packet lengths are not supported".into());
            };
            (tag, len)
        } else {
            let tag = (header >> 2) & 0x0f;
            let len_type = header & 0x03;
            let len = match len_type {
                0 => {
                    if pos >= data.len() {
                        return Err("truncated OpenPGP packet".into());
                    }
                    let n = data[pos] as usize;
                    pos += 1;
                    n
                }
                1 => {
                    if pos + 2 > data.len() {
                        return Err("truncated OpenPGP packet".into());
                    }
                    let n = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
                    pos += 2;
                    n
                }
                2 => {
                    if pos + 4 > data.len() {
                        return Err("truncated OpenPGP packet".into());
                    }
                    let n = u32::from_be_bytes([
                        data[pos],
                        data[pos + 1],
                        data[pos + 2],
                        data[pos + 3],
                    ]) as usize;
                    pos += 4;
                    n
                }
                _ => data.len() - pos,
            };
            (tag, len)
        };

        if len > data.len().saturating_sub(pos) {
            return Err("truncated OpenPGP packet body".into());
        }
        let body = &data[pos..pos + len];
        pos += len;

        if tag == 6 {
            // Public-Key packet: only v4 supported (the keys pantry pins are v4).
            if body.is_empty() {
                return Err("empty OpenPGP public key packet".into());
            }
            if body[0] != 4 {
                return Err(format!(
                    "unsupported OpenPGP key version {} (v4 expected)",
                    body[0]
                ));
            }
            if body.len() > u16::MAX as usize {
                return Err("oversized OpenPGP public key packet".into());
            }
            let mut sha = Sha1::new();
            sha.update(&[0x99]);
            sha.update(&(body.len() as u16).to_be_bytes());
            sha.update(body);
            out.push(hex_upper(&sha.finish()));
        }
    }

    Ok(out)
}

fn hex_upper(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

struct Sha1 {
    state: [u32; 5],
    length: u64,
    buffer: [u8; 64],
    buffer_len: usize,
}

impl Sha1 {
    fn new() -> Self {
        Self {
            state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0],
            length: 0,
            buffer: [0; 64],
            buffer_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        if self.buffer_len > 0 {
            let take = (64 - self.buffer_len).min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];
            if self.buffer_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffer_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    fn finish(mut self) -> [u8; 20] {
        let bit_len = self.length.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buffer_len != 56 {
            self.update(&[0]);
        }
        // `update` above changed `length`; write the original bit length directly.
        let mut block = self.buffer;
        block[56..64].copy_from_slice(&bit_len.to_be_bytes());
        self.compress(&block);

        let mut out = [0u8; 20];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }

        let mut a = self.state[0];
        let mut b = self.state[1];
        let mut c = self.state[2];
        let mut d = self.state[3];
        let mut e = self.state[4];

        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_known_vectors() {
        let mut s = Sha1::new();
        s.update(b"");
        assert_eq!(
            hex_upper(&s.finish()),
            "DA39A3EE5E6B4B0D3255BFEF95601890AFD80709"
        );

        let mut s = Sha1::new();
        s.update(b"abc");
        assert_eq!(
            hex_upper(&s.finish()),
            "A9993E364706816ABA3E25717850C26C9CD0D89D"
        );

        let mut s = Sha1::new();
        s.update(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        assert_eq!(
            hex_upper(&s.finish()),
            "84983E441C3BD26EBAAE4AA1F95129E5E54670F1"
        );
    }

    #[test]
    fn decodes_minimal_synthetic_key() {
        let armor = "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAE=\n-----END PGP PUBLIC KEY BLOCK-----\n";
        assert_eq!(
            fingerprints(armor.as_bytes()).unwrap(),
            vec!["BCC1653DA4E4393ADE89C8208E6D399CC45DFE81"]
        );
    }

    #[test]
    fn reads_committed_vendor_keys() {
        let edge = include_str!("../../feeds/microsoft-edge.toml");
        let docker = include_str!("../../feeds/docker.toml");
        assert!(edge.contains("BC528686B50D79E339D3721CEB3E94ADBE1229CF"));
        assert!(docker.contains("9DC858229FC7DD38854AE2D88D81803C0EBFCD88"));
    }

    #[test]
    fn rejects_garbage() {
        assert!(fingerprints(b"not a key").is_err());
        assert!(fingerprints(
            b"-----BEGIN PGP PUBLIC KEY BLOCK-----\n\n!!!\n-----END PGP PUBLIC KEY BLOCK-----\n"
        )
        .is_err());
    }

    #[test]
    fn rejects_malformed_base64_armor() {
        // Not a multiple of four characters.
        assert!(base64_decode("xgYEAAAAAAE").is_err());
        // Non-zero low bits in the final quantum before `=`.
        assert!(base64_decode("xgYEAAAAAAF=").is_err());
        assert!(base64_decode("xh==").is_err());
        // Padding inside a non-final group or in the wrong position.
        assert!(base64_decode("xgYEAAAAAAE=xgYEAAAAAAE=").is_err());
        assert!(base64_decode("xgYE====AAAAAAA=").is_err());
        // The valid synthetic key still decodes.
        assert_eq!(base64_decode("xgYEAAAAAAE=").unwrap().len(), 8);
        let armor = "-----BEGIN PGP PUBLIC KEY BLOCK-----\n\nxgYEAAAAAAF=\n-----END PGP PUBLIC KEY BLOCK-----\n";
        assert!(fingerprints(armor.as_bytes()).is_err());
    }
}
