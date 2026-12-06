//! Abstraction over the wire transport used to exchange raw KWP2000
//! request/response byte buffers with an ECU, so the higher-level
//! [`crate::kwp`]/[`crate::formula`] logic doesn't need to know whether the
//! bytes travel over K-Line ([`crate::kline::KLine`]) or CAN/ISO-TP
//! ([`CanTransport`]).

use crate::isotp::{self, IsoTpConfig};
use crate::slcan::Slcan;

/// Send a KWP2000 request payload and return the response payload.
pub trait KwpTransport {
    fn transact(&mut self, data: &[u8]) -> Result<Vec<u8>, String>;
}

/// KWP2000-over-CAN transport via a CANable-family SLCAN adapter.
pub struct CanTransport {
    slcan: Slcan,
    cfg: IsoTpConfig,
}

impl CanTransport {
    pub fn new(slcan: Slcan, cfg: IsoTpConfig) -> Self {
        Self { slcan, cfg }
    }
}

impl KwpTransport for CanTransport {
    fn transact(&mut self, data: &[u8]) -> Result<Vec<u8>, String> {
        isotp::transact(&mut self.slcan, &self.cfg, data)
    }
}
