// SPDX-License-Identifier: GPL-2.0-only
//! Parse DRM IN_FORMATS blob safely; preserve precise format/modifier pairs.
use std::collections::BTreeSet;
pub const XR24: u32 = u32::from_le_bytes(*b"XR24");
pub const XB24: u32 = u32::from_le_bytes(*b"XB24");
const HEADER: usize = 24;
const MOD_SIZE: usize = 24;
fn u32_at(data: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_ne_bytes(
        data.get(i..i.checked_add(4)?)?.try_into().ok()?,
    ))
}
fn u64_at(data: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_ne_bytes(
        data.get(i..i.checked_add(8)?)?.try_into().ok()?,
    ))
}
pub fn parse(data: &[u8]) -> Option<BTreeSet<(u32, u64)>> {
    if data.len() < HEADER
        || data.len() > 1024 * 1024
        || u32_at(data, 0)? != 1
        || u32_at(data, 4)? != 0
    {
        return None;
    }
    let nf = u32_at(data, 8)? as usize;
    let fo = u32_at(data, 12)? as usize;
    let nm = u32_at(data, 16)? as usize;
    let mo = u32_at(data, 20)? as usize;
    let fe = fo.checked_add(nf.checked_mul(4)?)?;
    let me = mo.checked_add(nm.checked_mul(MOD_SIZE)?)?;
    if nf == 0
        || nf > 4096
        || nm > 4096
        || fo < HEADER
        || mo < HEADER
        || fe > data.len()
        || me > data.len()
        || (nf > 0 && nm > 0 && fo < me && mo < fe)
    {
        return None;
    }
    let mut pairs = BTreeSet::new();
    for n in 0..nm {
        let i = mo + n * MOD_SIZE;
        let mask = u64_at(data, i)?;
        let offset = u32_at(data, i + 8)? as usize;
        if u32_at(data, i + 12)? != 0 {
            return None;
        }
        let modifier = u64_at(data, i + 16)?;
        for bit in 0..64 {
            if mask & (1u64 << bit) == 0 {
                continue;
            }
            let index = offset.checked_add(bit)?;
            if index >= nf {
                return None;
            }
            let fourcc = u32_at(data, fo + index * 4)?;
            if (fourcc == XR24 || fourcc == XB24) && modifier != (1 << 56) - 1 {
                pairs.insert((fourcc, modifier));
            }
        }
    }
    Some(pairs)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Vec<u8> {
        let mut d = vec![0; 56];
        for (i, v) in [1u32, 0, 2, 24, 1, 32, XR24, XB24].into_iter().enumerate() {
            d[i * 4..i * 4 + 4].copy_from_slice(&v.to_ne_bytes());
        }
        d[32..40].copy_from_slice(&2u64.to_ne_bytes());
        d[48..56].copy_from_slice(&0x0300000000000001u64.to_ne_bytes());
        d
    }
    #[test]
    fn exact_pair_not_cartesian() {
        let p = parse(&fixture()).unwrap();
        assert_eq!(
            p.into_iter().collect::<Vec<_>>(),
            vec![(XB24, 0x0300000000000001)]
        );
    }
    #[test]
    fn reject_bad_blob() {
        let d = fixture();
        for n in 0..d.len() {
            assert!(parse(&d[..n]).is_none());
        }
        let mut b = d.clone();
        b[36] = 0x80;
        assert!(parse(&b).is_none());
        let mut b = d.clone();
        b[20..24].copy_from_slice(&24u32.to_ne_bytes());
        assert!(parse(&b).is_none());
        let mut b = d;
        b[0] = 2;
        assert!(parse(&b).is_none());
    }
}
