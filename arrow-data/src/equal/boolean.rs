// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: See the NOTICE file distributed with this work for additional information regarding copyright ownership
// SPDX-FileContributor: Licensed to the Apache Software Foundation (ASF) under one or more contributor license agreements

use crate::data::{ArrayData, contains_nulls};
use arrow_buffer::bit_chunk_iterator::BitChunks;

use super::utils::{equal_bits, equal_len};

/// Returns true if the value data for the arrays is equal, assuming the null masks have
/// already been checked for equality
pub(super) fn boolean_equal(
    lhs: &ArrayData,
    rhs: &ArrayData,
    mut lhs_start: usize,
    mut rhs_start: usize,
    mut len: usize,
) -> bool {
    let lhs_values = lhs.buffers()[0].as_slice();
    let rhs_values = rhs.buffers()[0].as_slice();

    let contains_nulls = contains_nulls(lhs.nulls(), lhs_start, len);

    if !contains_nulls {
        // Optimize performance for starting offset at u8 boundary.
        if lhs_start.is_multiple_of(8)
            && rhs_start.is_multiple_of(8)
            && lhs.offset().is_multiple_of(8)
            && rhs.offset().is_multiple_of(8)
        {
            let quot = len / 8;
            if quot > 0
                && !equal_len(
                    lhs_values,
                    rhs_values,
                    lhs_start / 8 + lhs.offset() / 8,
                    rhs_start / 8 + rhs.offset() / 8,
                    quot,
                )
            {
                return false;
            }

            // Calculate for suffix bits.
            let rem = len % 8;
            if rem == 0 {
                return true;
            }

            let aligned_bits = len - rem;
            lhs_start += aligned_bits;
            rhs_start += aligned_bits;
            len = rem;
        }

        equal_bits(
            lhs_values,
            rhs_values,
            lhs_start + lhs.offset(),
            rhs_start + rhs.offset(),
            len,
        )
    } else {
        let lhs_nulls = lhs.nulls().unwrap();
        let l_off = lhs_start + lhs.offset();
        let r_off = rhs_start + rhs.offset();
        let v_off = lhs_start + lhs_nulls.offset();
        let valid = lhs_nulls.validity();

        let lhs_chunks = BitChunks::new(lhs_values, l_off, len);
        let rhs_chunks = BitChunks::new(rhs_values, r_off, len);
        let valid_chunks = BitChunks::new(valid, v_off, len);

        let body_equal = if (l_off | r_off | v_off).is_multiple_of(8) {
            let full_bytes = lhs_chunks.chunk_len() * 8;
            let l_bytes = &lhs_values[l_off / 8..l_off / 8 + full_bytes];
            let r_bytes = &rhs_values[r_off / 8..r_off / 8 + full_bytes];
            let v_bytes = &valid[v_off / 8..v_off / 8 + full_bytes];
            l_bytes
                .as_chunks::<8>()
                .0
                .iter()
                .zip(r_bytes.as_chunks::<8>().0)
                .zip(v_bytes.as_chunks::<8>().0)
                .all(|((lb, rb), vb)| {
                    let l = u64::from_le_bytes(*lb);
                    let r = u64::from_le_bytes(*rb);
                    let v = u64::from_le_bytes(*vb);
                    ((l ^ r) & v) == 0
                })
        } else {
            lhs_chunks
                .iter()
                .zip(rhs_chunks.iter())
                .zip(valid_chunks.iter())
                .all(|((l, r), v)| ((l ^ r) & v) == 0)
        };

        body_equal
            && ((lhs_chunks.remainder_bits() ^ rhs_chunks.remainder_bits())
                & valid_chunks.remainder_bits())
                == 0
    }
}
