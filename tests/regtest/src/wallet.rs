//! An ordinary wallet with one key, for whoever the group pays.

use bitcoin::{
    Address, Network,
    secp256k1::{Keypair, Secp256k1, rand::rngs::OsRng},
};

pub struct Wallet {
    address: Address,
}

impl Wallet {
    pub fn new() -> Self {
        let secp = Secp256k1::new();
        let (key, _) = Keypair::new(&secp, &mut OsRng).x_only_public_key();

        Self {
            address: Address::p2tr(&secp, key, None, Network::Regtest),
        }
    }

    pub fn address(&self) -> &Address {
        &self.address
    }
}
