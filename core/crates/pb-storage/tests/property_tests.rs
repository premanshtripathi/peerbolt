// Copyright (C) 2026 Premansh Tripathi
// SPDX-License-Identifier: GPL-3.0-only

use pb_storage::journal::{JournalRecord, JournalRecordType};
use pb_storage::sanitize::{SafeRelativePath, TargetOsProfile};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    fn prop_journal_record_encode_decode(
        type_code in 1u8..=4,
        key in proptest::array::uniform16(any::<u8>()),
        seg_index in any::<u32>(),
        hash in proptest::array::uniform32(any::<u8>()),
    ) {
        let record_type = match type_code {
            1 => JournalRecordType::SegDone,
            2 => JournalRecordType::FileDone,
            3 => JournalRecordType::PackDone,
            4 => JournalRecordType::FileAbort,
            _ => unreachable!(),
        };

        let record = JournalRecord {
            record_type,
            key,
            seg_index,
            hash,
        };

        let encoded = record.encode();
        prop_assert_eq!(encoded.len(), 57);

        let decoded = JournalRecord::decode(&encoded).expect("decode failed");
        prop_assert_eq!(decoded, record);
    }

    #[test]
    fn prop_path_sanitizer_invariants(
        raw_path in "[a-zA-Z0-9_.-]{1,30}(/[a-zA-Z0-9_.-]{1,30}){0,5}",
        profile_idx in 0u8..=2,
    ) {
        let profile = match profile_idx {
            0 => TargetOsProfile::WindowsOrFat,
            1 => TargetOsProfile::MacOs,
            _ => TargetOsProfile::Unix,
        };

        if let Ok(safe) = SafeRelativePath::from_wire_path(&raw_path, profile) {
            prop_assert!(!safe.as_str().is_empty());

            for comp in safe.components() {
                prop_assert!(!comp.is_empty());
                prop_assert_ne!(comp, ".");
                prop_assert_ne!(comp, "..");
                prop_assert!(comp.len() <= 255);

                if profile == TargetOsProfile::WindowsOrFat {
                    prop_assert_eq!(comp.trim_end_matches([' ', '.']), comp);
                    prop_assert!(!comp.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']));
                } else if profile == TargetOsProfile::MacOs {
                    prop_assert!(!comp.contains([':', '/']));
                } else {
                    prop_assert!(!comp.contains(['/', '\0']));
                }
            }
        }
    }
}
