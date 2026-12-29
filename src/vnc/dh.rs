//! Apple's Diffie-Hellman sign-in (security type 30), which wayvnc offers
//! when told to relax its encryption, as macOS does: the user name and
//! password go encrypted with a key both sides agree on, and the session
//! after them goes as it is, but for macOS, which encrypts it after with a
//! key wrapped in that one.

use crypto_bigint::BoxedUint;
use md5::{Digest, Md5};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use aes::Aes128;
use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockEncrypt, KeyInit};

use super::group::{self, Group};
use super::handshake::early;
use crate::remote::Failure;
use crate::remote::route::Stream;

pub(super) const APPLE_DH: u8 = 30;

/// Each of the user name and the password takes this many bytes.
const FIELD: usize = 64;

/// Sign in, and return the key agreed on, which macOS wraps the session's
/// first key in.
pub(super) async fn sign_in(
    stream: &mut Box<dyn Stream>,
    username: &str,
    password: &str,
) -> Result<[u8; 16], Failure> {
    let generator = stream.read_u16().await.map_err(early)?;
    let size = usize::from(stream.read_u16().await.map_err(early)?);
    if !(16..=1024).contains(&size) {
        return Err(Failure::Protocol(format!(
            "a Diffie-Hellman key of {size} bytes"
        )));
    }
    let mut numbers = vec![0; size * 2];
    stream.read_exact(&mut numbers).await.map_err(early)?;
    let (prime, theirs) = numbers.split_at(size);
    let (ours, shared) = agree(generator, prime, theirs)?;
    let key = Md5::digest(shared);

    let mut credentials = credentials(username, password)?;
    let cipher = Aes128::new(&key);
    for block in credentials.chunks_mut(16) {
        cipher.encrypt_block(GenericArray::from_mut_slice(block));
    }
    let mut message = credentials.to_vec();
    message.extend(ours);
    stream.write_all(&message).await.map_err(early)?;
    stream.flush().await.map_err(early)?;
    Ok(key.into())
}

/// This side's public number and the key agreed on with `theirs`, each as
/// long as the prime came.
fn agree(generator: u16, prime: &[u8], theirs: &[u8]) -> Result<(Vec<u8>, Vec<u8>), Failure> {
    let size = prime.len();
    let group = Group::new(prime)
        .ok_or_else(|| Failure::Protocol("a Diffie-Hellman prime that is none".into()))?;
    let mut secret = vec![0; size];
    super::random(&mut secret);
    let secret = BoxedUint::from_be_slice_vartime(&secret);
    let ours = group.number(&generator.to_be_bytes()).pow(&secret);
    let shared = group.number(theirs).pow(&secret);
    Ok((group::bytes(&ours, size), group::bytes(&shared, size)))
}

/// The user name and password as Apple's sign-ins take them, before they
/// are encrypted: 64 bytes each, NUL-terminated, the rest random.
pub(super) fn credentials(username: &str, password: &str) -> Result<[u8; FIELD * 2], Failure> {
    let mut credentials = [0; FIELD * 2];
    super::random(&mut credentials);
    for (field, text) in credentials.chunks_mut(FIELD).zip([username, password]) {
        let text = text.as_bytes();
        if text.len() >= FIELD {
            return Err(Failure::Protocol(
                "a user name or password of 64 bytes or more".into(),
            ));
        }
        field[..text.len()].copy_from_slice(text);
        field[text.len()] = 0;
    }
    Ok(credentials)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_agree_on_a_key() {
        // RFC 2409's 768-bit prime.
        let prime = [
            0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xc9, 0x0f, 0xda, 0xa2, 0x21, 0x68,
            0xc2, 0x34, 0xc4, 0xc6, 0x62, 0x8b, 0x80, 0xdc, 0x1c, 0xd1, 0x29, 0x02, 0x4e, 0x08,
            0x8a, 0x67, 0xcc, 0x74, 0x02, 0x0b, 0xbe, 0xa6, 0x3b, 0x13, 0x9b, 0x22, 0x51, 0x4a,
            0x08, 0x79, 0x8e, 0x34, 0x04, 0xdd, 0xef, 0x95, 0x19, 0xb3, 0xcd, 0x3a, 0x43, 0x1b,
            0x30, 0x2b, 0x0a, 0x6d, 0xf2, 0x5f, 0x14, 0x37, 0x4f, 0xe1, 0x35, 0x6d, 0x6d, 0x51,
            0xc2, 0x45, 0xe4, 0x85, 0xb5, 0x76, 0x62, 0x5e, 0x7e, 0xc6, 0xf4, 0x4c, 0x42, 0xe9,
            0xa6, 0x3a, 0x36, 0x20, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff,
        ];
        let group = Group::new(&prime).unwrap();
        let power = BoxedUint::from_be_slice_vartime(&[0x5a; 96]);
        let theirs = group::bytes(&group.number(&[2]).pow(&power), 96);
        let (ours, shared) = agree(2, &prime, &theirs).ok().unwrap();
        assert_eq!((ours.len(), shared.len()), (96, 96));
        assert_eq!(group::bytes(&group.number(&ours).pow(&power), 96), shared);
        // An even number is no prime.
        assert!(agree(2, &[2; 16], &[3; 16]).is_err());
    }
}
