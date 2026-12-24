/// Fixed-point math helpers (18-decimal, i128-based with 256-bit intermediate).

/// Fixed-point scale constant: 1e18 = 1.0 in 18-decimal.
pub const SCALE: i128 = 1_000_000_000_000_000_000i128;

/// Multiply `a * b` and divide by `c` without overflowing intermediate 128-bit products.
pub fn mul_div(a: i128, b: i128, c: i128) -> i128 {
    if c == 0 {
        panic!("mul_div: division by zero");
    }
    if a == 0 || b == 0 {
        return 0;
    }
    if let Some(prod) = a.checked_mul(b) {
        return prod / c;
    }

    let neg = (a < 0) ^ (b < 0) ^ (c < 0);
    let ua = a.unsigned_abs();
    let ub = b.unsigned_abs();
    let uc = c.unsigned_abs();

    let (hi, lo) = mul_u128_to_u256(ua, ub);
    let q = div_u256_by_u128(hi, lo, uc);

    let res = i128::try_from(q).expect("mul_div: result overflow");
    if neg {
        -res
    } else {
        res
    }
}

fn mul_u128_to_u256(a: u128, b: u128) -> (u128, u128) {
    let a_lo = a as u64 as u128;
    let a_hi = a >> 64;
    let b_lo = b as u64 as u128;
    let b_hi = b >> 64;

    let ll = a_lo * b_lo;
    let lh = a_lo * b_hi;
    let hl = a_hi * b_lo;
    let hh = a_hi * b_hi;

    let mid = (ll >> 64) + (lh as u64 as u128) + (hl as u64 as u128);
    let lo = (ll as u64 as u128) | (mid << 64);
    let hi = hh + (lh >> 64) + (hl >> 64) + (mid >> 64);
    (hi, lo)
}

fn div_u256_by_u128(hi: u128, lo: u128, d: u128) -> u128 {
    if hi >= d {
        panic!("mul_div: result overflow");
    }
    let mut rem = hi;
    let mut quot: u128 = 0;

    for i in (0..128).rev() {
        let bit = (lo >> i) & 1;
        let carry = rem >> 127;
        rem = (rem << 1) | bit;
        if carry != 0 || rem >= d {
            rem = rem.wrapping_sub(d);
            quot |= 1u128 << i;
        }
    }
    quot
}
