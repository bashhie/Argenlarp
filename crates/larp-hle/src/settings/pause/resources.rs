//! Hash-checked in-memory RBF edits. No game resource is written to disk.
//! Adapted from larpcity/larp PR #2530, GPL-3.0-or-later, head ff01eebe.

use std::{ops::Range, sync::OnceLock};
pub(super) const PREFIX_LEN: usize = 4096;

pub(super) struct Resource {
    prefix: &'static str,
    original: &'static str,
    pub size: usize,
    edit: fn(&[u8]) -> Vec<u8>,
    pub patched: OnceLock<Vec<u8>>,
}

impl Resource {
    pub fn matches(&self, prefix: blake3::Hash) -> bool {
        prefix.to_hex().as_str() == self.prefix
    }
    pub fn patch(&self, original: &[u8]) -> Option<Vec<u8>> {
        (original.len() == self.size && blake3::hash(original).to_hex().as_str() == self.original)
            .then(|| (self.edit)(original))
    }
}

pub(super) static RESOURCES: [Resource; 2] = [
    Resource {
        prefix: "60a78c146b9d12f379a708de591e7bb83165c218541c32ced23c6c14438ceebd",
        original: "59c81740e002a54dceca862864511dc964e4be007b849cf9b01739eec336feb5",
        size: 106_766,
        edit: screen,
        patched: OnceLock::new(),
    },
    Resource {
        prefix: "0f78236c8ecf2d1c0c363416a0a29638e1fdd687cbba7749a5dd0f3f897875f0",
        original: "22339b366acc34cad6db56ebf0ce7b7a7be8a9aa7a6ee0f015c8555ae278a0d4",
        size: 10_614,
        edit: flow,
        patched: OnceLock::new(),
    },
];

fn clone_object(
    source: &[u8],
    span: Range<usize>,
    edits: &[(Range<usize>, &str, bool)],
) -> Vec<u8> {
    let mut result = Vec::new();
    let mut cursor = span.start;
    for (range, value, nul) in edits {
        result.extend_from_slice(&source[cursor..range.start]);
        if *nul {
            result.extend_from_slice(&((value.len() + 1) as u32).to_le_bytes());
            result.extend_from_slice(value.as_bytes());
            result.push(0);
        } else {
            result.extend_from_slice(&(value.len() as u16).to_le_bytes());
            result.extend_from_slice(value.as_bytes());
        }
        cursor = range.end;
    }
    result.extend_from_slice(&source[cursor..span.end]);
    result
}

fn screen(source: &[u8]) -> Vec<u8> {
    let row = clone_object(
        source,
        42_533..49_476,
        &[
            (43_104..43_120, "to_larp_settings", true),
            (44_918..44_948, "PREFAB_List_Item_LarpSettings", true),
            (48_906..48_922, "LARP_PAUSE_SETTINGS", true),
        ],
    );
    let (before, after) = source.split_at(49_476);
    [before, &row, after].concat()
}

fn flow(source: &[u8]) -> Vec<u8> {
    let link = clone_object(
        source,
        3_909..3_983,
        &[
            (3_919..3_932, "to_larp_settings", false),
            (3_958..3_975, "larp_settings_event", true),
        ],
    );
    let event = clone_object(
        source,
        8_026..8_187,
        &[
            (8_044..8_063, "larp_settings_event", true),
            (8_111..8_125, "LARP_OPEN_SETTINGS", true),
        ],
    );
    let return_link = clone_object(source, 5_436..5_540, &[(5_454..5_460, "next", false)]);
    [
        &source[..3_983],
        &link,
        &source[3_983..10_323],
        &event,
        &return_link,
        &[0xff; 4],
        &source[10_323..],
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mismatched_or_truncated_resources_are_never_edited() {
        for resource in &RESOURCES {
            assert!(resource.patch(&[]).is_none());
            assert!(resource.patch(&vec![0; resource.size]).is_none());
        }
    }
    #[test]
    fn cloned_objects_preserve_surrounding_bytes_and_encode_string_lengths() {
        let source = b"abcdefghijklmnop";
        let cloned = clone_object(
            source,
            2..14,
            &[(4..8, "hello", true), (10..12, "x", false)],
        );
        let mut expected = b"cd".to_vec();
        expected.extend_from_slice(&6u32.to_le_bytes());
        expected.extend_from_slice(b"hello\0ij");
        expected.extend_from_slice(&1u16.to_le_bytes());
        expected.extend_from_slice(b"xmn");
        assert_eq!(cloned, expected);
        assert_eq!(source, b"abcdefghijklmnop");
    }
}
