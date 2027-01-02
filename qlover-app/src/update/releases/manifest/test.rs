use minisign::{KeyAlgorithm, KeyPair};
use proptest::prelude::*;
use test_strategy::proptest;

use super::*;

/// Returns a signature of a text with the public key.
fn sign(text: &str) -> (String, String) {
    let pair = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
    let signature = minisign::sign(None, &pair.sk, text.as_bytes(), None, None).unwrap();
    let key = pair.pk.to_box().unwrap().into_string();
    (signature.into_string(), key)
}

/// Checks that hexadecimal digits are those of the bytes.
#[proptest]
fn digits_are_those_of_the_bytes(bytes: Vec<u8>) {
    let digits = hex(&bytes);
    let pairs = (0..bytes.len()).map(|i| u8::from_str_radix(&digits[2 * i..2 * i + 2], 16));
    prop_assert_eq!(pairs.collect::<Result<Vec<_>, _>>().unwrap(), bytes);
    prop_assert_eq!(digits.to_lowercase(), digits);
}

/// Checks that a manifest is read only as it was signed, and only by the key that signed it.
#[proptest]
fn only_a_signed_manifest_is_read(size: u64, at: prop::sample::Index, flip: bool, other_key: bool) {
    let text = format!(
        r#"{{"version": "1.2.3", "files": {{"macos": {{"name": "a", "size": {size}, "sha256": "b"}}}}}}"#
    );
    let (signature, key) = sign(&text);
    let key = if other_key { sign(&text).1 } else { key };
    let mut bytes = text.clone().into_bytes();
    if flip {
        let at = at.index(bytes.len());
        bytes[at] ^= 1;
    }
    let read = Manifest::verify(&String::from_utf8(bytes).unwrap(), &signature, &key);
    if flip || other_key {
        prop_assert!(matches!(read, Err(ManifestError::Signature(_))));
    } else {
        let read = read.unwrap();
        prop_assert_eq!(read.version, Version::new(1, 2, 3));
        prop_assert_eq!(read.files["macos"].size, size);
    }
}

#[test]
fn the_public_key_of_qlover_is_valid() {
    PublicKey::decode(crate::update::releases::PUBLIC_KEY).unwrap();
}
