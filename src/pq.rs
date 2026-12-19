//! Match PQ transparent outputs by their receiver, including when the wallet
//! reports an address with additional receivers for an incoming payment.

use zcash_address::unified::{Address, Container, Encoding, PqReceiver, PqScheme, Receiver};

/// Only a PQ-only address unambiguously requests a PQ transparent payment.
/// The wallet validates the network and ownership separately.
pub(crate) fn receiver(address: &str) -> Option<PqReceiver> {
    let (_, _, ua) = Address::decode(address).ok()?;
    match ua.items().as_slice() {
        [Receiver::PqTransparent(pq)] if pq.scheme() == PqScheme::Bonsai => Some(*pq),
        _ => None,
    }
}

pub(crate) fn contains(address: &str, receiver: PqReceiver) -> bool {
    Address::decode(address)
        .is_ok_and(|(_, _, ua)| ua.items().contains(&Receiver::PqTransparent(receiver)))
}
