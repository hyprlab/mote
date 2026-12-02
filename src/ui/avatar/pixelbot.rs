//! DiceBear's Pixelbot (https://www.dicebear.com), CC0 1.0: the cells
//! each eye and mouth lights, as (column, row) on its 12 by 12 grid,
//! and Mote's colors for it. Written by tools/gen-pixelbot.py; don't edit.

pub(super) const BACKGROUNDS: &[u32] = &[0xf0143c, 0xff6a00, 0x1e6bff, 0x5a3dff, 0x9b30ff, 0xd914f0, 0xff1f8e, 0x00a65a, 0x00a693, 0x00a3d9];

pub(super) const GLOWS: &[u32] = &[0xa5f3fc, 0x99f6e4, 0xbbf7d0, 0xd9f99d, 0xfef08a, 0xfed7aa, 0xfbcfe8, 0xddd6fe, 0xffffff];

pub(super) const EYES: &[&[(u8, u8)]] = &[
    // round
    &[(3, 3), (8, 3), (2, 4), (3, 4), (4, 4), (7, 4), (8, 4), (9, 4), (3, 5), (8, 5)],
    // happy
    &[(3, 4), (8, 4), (2, 5), (4, 5), (7, 5), (9, 5)],
    // blocks
    &[(2, 4), (3, 4), (8, 4), (9, 4), (2, 5), (3, 5), (8, 5), (9, 5)],
    // soft
    &[(2, 5), (3, 5), (4, 5), (7, 5), (8, 5), (9, 5)],
    // tall
    &[(2, 3), (3, 3), (8, 3), (9, 3), (2, 4), (3, 4), (8, 4), (9, 4), (2, 5), (3, 5), (8, 5), (9, 5)],
    // slim
    &[(3, 4), (8, 4), (3, 5), (8, 5)],
    // wide
    &[(2, 4), (3, 4), (4, 4), (7, 4), (8, 4), (9, 4), (2, 5), (3, 5), (4, 5), (7, 5), (8, 5), (9, 5)],
];

pub(super) const MOUTHS: &[&[(u8, u8)]] = &[
    // smile
    &[(4, 8), (7, 8), (5, 9), (6, 9)],
    // bigSmile
    &[(3, 8), (8, 8), (4, 9), (5, 9), (6, 9), (7, 9)],
    // flat
    &[(4, 9), (5, 9), (6, 9), (7, 9)],
    // tiny
    &[(5, 9), (6, 9)],
    // open
    &[(5, 8), (6, 8), (5, 9), (6, 9)],
];
