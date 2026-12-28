//! Stops floods of requests without knowing who sends them.
//!
//! Addresses are never written anywhere. In memory there is only a hash of them, made with a
//! random key that is thrown away every hour together with all counts.

use std::{
    collections::HashMap,
    hash::{BuildHasher, Hash, Hasher, RandomState},
    net::IpAddr,
    sync::Mutex,
    time::{Duration, Instant},
};

const LIFE: Duration = Duration::from_secs(3600);
/// Above this many visitors in memory we start again, so that a flood cannot fill it.
const MOST: usize = 500_000;

struct Counts {
    key: RandomState,
    born: Instant,
    /// Requests that are left, and when we last looked.
    left: HashMap<u64, (f32, Instant)>,
}

impl Counts {
    fn new(now: Instant) -> Counts {
        Counts { key: RandomState::new(), born: now, left: HashMap::new() }
    }
}

pub struct Limit {
    counts: Mutex<Counts>,
    /// Requests that may come at once.
    burst: f32,
    per_second: f32,
}

impl Limit {
    pub fn new(burst: u32, per_minute: u32) -> Limit {
        Limit {
            counts: Mutex::new(Counts::new(Instant::now())),
            burst: burst as f32,
            per_second: per_minute as f32 / 60.0,
        }
    }

    pub fn allows(&self, ip: IpAddr) -> bool {
        self.allows_at(ip, Instant::now())
    }

    fn allows_at(&self, ip: IpAddr, now: Instant) -> bool {
        let mut c = self.counts.lock().unwrap_or_else(|e| e.into_inner());
        if now.duration_since(c.born) >= LIFE || c.left.len() >= MOST {
            *c = Counts::new(now);
        }
        let mut h = c.key.build_hasher();
        group(ip).hash(&mut h);
        let id = h.finish();
        let (left, last) = c.left.entry(id).or_insert((self.burst, now));
        *left = (*left + now.duration_since(*last).as_secs_f32() * self.per_second).min(self.burst);
        *last = now;
        let allowed = *left >= 1.0;
        if allowed {
            *left -= 1.0;
        }
        allowed
    }
}

/// One home has a whole /64 of IPv6 addresses, so they count as one.
fn group(ip: IpAddr) -> [u8; 8] {
    match ip.to_canonical() {
        IpAddr::V4(v4) => {
            let [a, b, c, d] = v4.octets();
            [0, 0, 0, 0, a, b, c, d]
        }
        IpAddr::V6(v6) => {
            let mut out = [0; 8];
            out.copy_from_slice(&v6.octets()[..8]);
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_is_stopped_and_then_forgiven() {
        let limit = Limit::new(3, 60);
        let (ip, other): (IpAddr, IpAddr) = ("1.2.3.4".parse().unwrap(), "1.2.3.5".parse().unwrap());
        let now = Instant::now();
        assert_eq!((0..5).filter(|_| limit.allows_at(ip, now)).count(), 3);
        assert!(limit.allows_at(other, now));
        assert!(limit.allows_at(ip, now + Duration::from_secs(1)));
        assert!(!limit.allows_at(ip, now + Duration::from_secs(1)));
    }

    #[test]
    fn everything_is_forgotten_after_an_hour() {
        let limit = Limit::new(1, 1);
        let now = Instant::now();
        limit.allows_at("1.2.3.4".parse().unwrap(), now);
        limit.allows_at("1.2.3.5".parse().unwrap(), now + LIFE);
        assert_eq!(limit.counts.lock().unwrap().left.len(), 1);
    }

    #[test]
    fn one_home_counts_once() {
        assert_eq!(group("2001:db8:1:2::1".parse().unwrap()), group("2001:db8:1:2:ffff::9".parse().unwrap()));
        assert_eq!(group("::ffff:1.2.3.4".parse().unwrap()), group("1.2.3.4".parse().unwrap()));
        assert_ne!(group("1.2.3.4".parse().unwrap()), group("1.2.3.5".parse().unwrap()));
    }
}
