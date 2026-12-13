# Shader quality and correctness

Status: **PARTIALLY IMPLEMENTED**. In-game visual equivalence **NOT TESTED**.

Whiskey's fog bounds fix originates in LarpCity PR #2998. The exact classifier
has native-code length 2,240 and FNV-1a `344d95a200f626b7`. Four data rules mask
unsigned X/Y outside the grid before worklist reservation, preserving offsets,
the lookup table and barriers before the guard. The candidate uses the existing
per-program rule fingerprint, rather than globally changing the binding ABI.
Synthetic tests decode actual guard operands and cover odd grids, duplicate or
missing visible tiles, unsigned extremes and the 2,048-axis maximum.

PR #2998 supplies external RTX 4090/5090 evidence of stale fog tiles. That is
upstream evidence, not this RTX 5060 Ti candidate's gameplay validation. Whiskey's
sun tile material-flag edits are a distinct change and remain **DEFERRED**;
fixing atmospheric bounds alone must not be advertised as eliminating every
reported black-square cause.

Aexis's unsigned-to-float zero-guard simplification keeps the same multiply and
rounding for finite nonnegative <=32-bit unsigned conversions times a positive
normal scale. Negative, subnormal, NaN, infinity, signed conversions and arbitrary
float inputs are excluded. Unit proof is not a scene or occupancy measurement.

The four promoted-interface replacement shaders are not activated. The shared
volumetric rewrite also changes arithmetic: legacy zero-aware products become
ordinary multiplies and one FMA becomes multiplication plus accumulation. The
comments assume finite inputs; HDR/temporal comparisons and nonfinite-input
analysis are still required. It is **DEFERRED**.

All 108 HLSL sources compiled with DXC validation. No matched scene pairs,
SSIM/PSNR, temporal shadow/reflection sequences, camera pans, docks/railings,
foliage/weather/settings sweeps or human image inspection establish this
candidate's quality. No quality reduction is accepted as a measured speedup.
