//! Fresh UUIDv7s for `client_request_id`s.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use stead_protocol::UuidV7;

/// A fresh UUIDv7 (RFC 9562): the Unix time in milliseconds, then 74 random bits.
///
/// The random bits come from std's randomly keyed SipHash over a process-wide counter, so
/// two ids from one process never collide, and ids from different processes collide no
/// more often than random ones would. They needn't be secret: an id only has to be unique
/// to its sender.
pub fn new_v7() -> UuidV7 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let count = COUNTER.fetch_add(1, Ordering::Relaxed);
    let random = |salt: u64| {
        let mut hasher = RandomState::new().build_hasher();
        hasher.write_u64(count);
        hasher.write_u64(salt);
        hasher.finish()
    };
    let random = u128::from(random(0)) << 64 | u128::from(random(1));
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis())
        & ((1 << 48) - 1);
    // 48 bits of time, version 7, 12 random bits, the 0b10 variant, 62 random bits.
    let value = millis << 80
        | 0x7 << 76
        | (random >> 64 & 0xfff) << 64
        | 0b10 << 62
        | (random & ((1 << 62) - 1));
    UuidV7::from_u128(value).expect("the version and variant bits are set")
}

#[cfg(test)]
mod tests {
    use super::new_v7;
    use std::collections::HashSet;

    #[test]
    fn ids_are_distinct() {
        let ids: HashSet<_> = (0..10_000).map(|_| new_v7()).collect();
        assert_eq!(ids.len(), 10_000);
    }
}
