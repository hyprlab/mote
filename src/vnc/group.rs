//! Arithmetic modulo a prime, for the Diffie-Hellman and SRP sign-ins, in
//! constant time: how long it takes says nothing about the secrets in it.

use crypto_bigint::modular::{BoxedMontyForm, BoxedMontyParams};
use crypto_bigint::{BoxedUint, Odd};

/// The numbers modulo a prime.
pub(super) struct Group {
    params: BoxedMontyParams,
}

impl Group {
    /// The group of a big-endian prime, or none where it can't be one: an
    /// even number, zero included, or one.
    pub(super) fn new(prime: &[u8]) -> Option<Self> {
        let prime = BoxedUint::from_be_slice_vartime(prime);
        if prime <= BoxedUint::one() {
            return None;
        }
        let prime = Odd::new(prime).into_option()?;
        Some(Self {
            params: BoxedMontyParams::new_vartime(prime),
        })
    }

    /// A big-endian number, modulo the prime.
    pub(super) fn number(&self, bytes: &[u8]) -> BoxedMontyForm {
        let prime = self.params.modulus().as_nz_ref();
        let number = BoxedUint::from_be_slice_vartime(bytes).rem(prime);
        BoxedMontyForm::new(number, &self.params)
    }
}

/// `number` big-endian, in exactly `size` bytes, which the group's numbers
/// have to fit in.
pub(super) fn bytes(number: &BoxedMontyForm, size: usize) -> Vec<u8> {
    fixed(&number.retrieve().to_be_bytes(), size)
}

/// A big-endian number in exactly `size` bytes.
pub(super) fn fixed(number: &[u8], size: usize) -> Vec<u8> {
    let mut out = vec![0; size.saturating_sub(number.len())];
    out.extend_from_slice(&number[number.len().saturating_sub(size)..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raises_numbers_modulo_a_prime() {
        // 2^10 mod 1009 = 15, in more bytes than the prime takes too.
        let group = Group::new(&[0x03, 0xf1]).unwrap();
        let power = BoxedUint::from_be_slice_vartime(&[10]);
        assert_eq!(bytes(&group.number(&[2]).pow(&power), 2), [0, 15]);
        assert_eq!(bytes(&group.number(&[2]).pow(&power), 4), [0, 0, 0, 15]);
        // A number past the prime comes down to what is left of it, even
        // one of many more bytes: 2^80 mod 1009 = 15^8 mod 1009.
        assert_eq!(bytes(&group.number(&[0x03, 0xf3]), 2), [0, 2]);
        let mut long = [0; 11];
        long[0] = 1;
        let eight = BoxedUint::from_be_slice_vartime(&[8]);
        assert_eq!(group.number(&long), group.number(&[15]).pow(&eight));
    }

    #[test]
    fn turns_away_what_is_no_prime() {
        assert!(Group::new(&[]).is_none());
        assert!(Group::new(&[0; 16]).is_none());
        assert!(Group::new(&[0, 1]).is_none());
        assert!(Group::new(&[0xff, 0xfe]).is_none());
    }
}
