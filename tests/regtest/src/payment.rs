//! Building a Bitcoin payment, up to the point where it needs a signature.

use std::fmt;

use bitcoin::{
    Address, Amount, Network, OutPoint, TapSighashType, Transaction, TxIn, TxOut,
    absolute::LockTime,
    consensus::encode::serialize,
    hashes::Hash,
    secp256k1::schnorr::Signature,
    sighash::{Prevouts, SighashCache},
    transaction::Version,
};

use crate::Result;

const FEE: Amount = Amount::from_sat(500);

/// Some bitcoin that hasn't been spent yet.
#[derive(Clone)]
pub struct Coin {
    pub id: OutPoint,
    pub output: TxOut,
}

impl Coin {
    pub fn value(&self) -> Amount {
        self.output.value
    }
}

pub struct Payment {
    coin: Coin,
    transaction: Transaction,
}

impl Payment {
    /// Spends `coin`: `sats` go to `to`, and the rest goes back to `change`.
    pub fn new(coin: Coin, to: &Address, sats: u64, change: &Address) -> Result<Self> {
        let amount = Amount::from_sat(sats);
        let left = coin.value().checked_sub(amount + FEE).ok_or(
            "the coin is too small. Mining rewards shrink on regtest, so start a fresh network",
        )?;

        let transaction = Transaction {
            version: Version::TWO,
            lock_time: LockTime::ZERO,
            input: vec![TxIn {
                previous_output: coin.id,
                ..Default::default()
            }],
            output: vec![
                TxOut {
                    value: amount,
                    script_pubkey: to.script_pubkey(),
                },
                TxOut {
                    value: left,
                    script_pubkey: change.script_pubkey(),
                },
            ],
        };

        Ok(Self { coin, transaction })
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        serialize(&self.transaction)
    }

    /// The 32 bytes that Bitcoin wants signed. They cover the coin and every
    /// output, so changing anything makes the signature useless.
    pub fn hash(&self) -> Result<[u8; 32]> {
        let hash = SighashCache::new(&self.transaction).taproot_key_spend_signature_hash(
            0,
            &Prevouts::All(&[&self.coin.output]),
            TapSighashType::Default,
        )?;

        Ok(hash.to_byte_array())
    }

    /// Attaches the signature, which makes the payment ready to send.
    pub fn sign_with(mut self, signature: Signature) -> Transaction {
        self.transaction.input[0].witness.push(signature.as_ref());

        self.transaction
    }
}

/// What a member should see before approving, read from the payment itself.
impl fmt::Display for Payment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for output in &self.transaction.output {
            let address = Address::from_script(&output.script_pubkey, Network::Regtest)
                .map_err(|_| fmt::Error)?;
            writeln!(f, "  {} to {address}", output.value)?;
        }

        writeln!(f, "  {FEE} fee")
    }
}
