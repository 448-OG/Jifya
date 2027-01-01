//! A Jifya group. Key setup and signing are both done by `frost-dkg-ops`.

use bitcoin::{
    Address, Network, XOnlyPublicKey, key::TweakedPublicKey, secp256k1::schnorr::Signature,
};
use frost_dkg_ops::{
    DkgStateHandler,
    memory::{ClientMemNetwork, ClientStorage, RemoteServer, SharedServer, SharedStorage},
};
use frost_dkg_types::{
    Byte32Array, FrostCredentialSeed, FrostMessageSigners, FrostSigningEvent,
    FrostSigningEventState, MinMaxParticipants, ReceivedEventAcks, ReceivedSignatureShares, SldTld,
    Tai64NTimestamp,
};
// This is the whole switch from Ed25519. Everything below works with either.
use frost_secp256k1_tr::Secp256K1Sha256TR as Taproot;

use crate::{Result, payment::Payment};

type Member = DkgStateHandler<Taproot, SharedStorage, ClientMemNetwork>;

pub struct Group {
    id: SldTld,
    relay: SharedServer,
    members: Vec<(String, Member)>,
    threshold: u16,
    address: Address,
}

impl Group {
    /// Runs Jifya's key setup. Each member has their own storage, and they only
    /// talk to each other through the relay.
    pub async fn new(threshold: u16, names: &[&str]) -> Result<Self> {
        let id = SldTld::new("example.com", Byte32Array::default())?;
        let relay = RemoteServer::shared(MinMaxParticipants {
            min: threshold,
            max: names.len() as u16,
        });

        let mut members = Vec::new();
        for name in names {
            let storage = ClientStorage::init().await?;
            let network = ClientMemNetwork::init(&relay).await?;
            let member = Member::init(Taproot, storage, network).await?;

            member.set_new_sld_tld(id.clone()).await?;
            member.set_credential(&id, seed(name)?).await?;
            member.set_dkg_participants(&id).await?;
            members.push((name.to_string(), member));
        }

        for (_, member) in &members {
            member.round1_dkg_broadcast(&id).await?;
        }
        for (_, member) in &members {
            member.receive_round1_dkg_broadcast(&id).await?;
        }
        for (_, member) in &members {
            member.round2_dkg_unicast(&id).await?;
        }
        for (_, member) in &members {
            member.receive_round2_unicast(&id).await?;
        }
        for (_, member) in &members {
            member.finalize(&id).await?;
        }

        // Everyone has worked out the same group key, so any member's copy will do
        let key = members[0].1.get_finalized_public_package(&id).await?;
        let key = key.to_frost::<Taproot>()?.verifying_key().serialize()?;

        Ok(Self {
            id,
            relay,
            members,
            threshold,
            address: taproot_address(&key)?,
        })
    }

    pub fn address(&self) -> &Address {
        &self.address
    }

    /// Asks the named members to approve. The others are away and never answer.
    pub async fn approve(&self, payment: &Payment, names: &[&str]) -> Result<Signature> {
        let members: Vec<_> = self
            .members
            .iter()
            .filter(|(name, _)| names.contains(&name.as_str()))
            .collect();

        // 1. Every phone gets the same request: the payment, and the hash to sign
        let everyone = self.members.iter().map(|(name, _)| seed(name));
        let event = FrostSigningEvent::new(
            FrostMessageSigners(everyone.collect::<Result<_>>()?),
            self.id.clone(),
        )?
        .add_metadata(payment.to_bytes())?
        .set_payment_hash(payment.hash()?);

        // 2. Each phone works out the hash again from the payment on its screen,
        //    then answers the relay
        self.relay.lock().await.acks.clear();
        for (name, member) in &members {
            if event.payment_hash() != Some(payment.hash()?) {
                return Err(format!("{name} was asked to sign a different payment").into());
            }
            member
                .receive_signing_event(self.id.clone(), event.clone())
                .await?;
            println!("  {name} approved");
        }

        // 3. Each phone gets everyone's answers. With enough of them, it makes its
        //    part of the signature
        let acks = ReceivedEventAcks {
            compiled_at: Tai64NTimestamp::now(),
            state: FrostSigningEventState::Signal,
            sld_tld: self.id.to_storage_key(),
            store_key: event.to_storage_key(),
            acks: self.relay.lock().await.acks.clone(),
        };
        self.relay.lock().await.shares.clear();
        for (name, member) in &members {
            let (updated, errors) = member.receive_signal_acks(acks.clone()).await?;
            if !errors.is_empty() {
                return Err(format!("{name}'s phone found a problem: {errors:?}").into());
            }
            if updated.get_state() != FrostSigningEventState::Round2 {
                return Err(format!(
                    "{} approved, but {} are needed",
                    updated.accepted().len(),
                    self.threshold
                )
                .into());
            }
        }

        // 4. Each phone adds the parts together into one signature
        let shares = ReceivedSignatureShares {
            compiled_at: Tai64NTimestamp::now(),
            event_key: event.to_storage_key(),
            shares: self.relay.lock().await.shares.clone(),
        };
        for (_, member) in &members {
            member
                .process_round2_signature_shares(self.id.clone(), shares.clone())
                .await?;
        }

        // Every phone now has the same signature, so read it from the first one
        let storage = members[0].1.storage().read().await;
        let signature = storage.events[&event.to_storage_key().0]
            .signature
            .as_ref()
            .ok_or("the signature is missing")?
            .decode::<Taproot>()?;

        Ok(Signature::from_slice(&signature.serialize()?)?)
    }
}

fn seed(name: &str) -> Result<FrostCredentialSeed> {
    Ok(FrostCredentialSeed::new_with_username::<Taproot>(name)?)
}

fn taproot_address(group_key: &[u8]) -> Result<Address> {
    // FROST writes 33 bytes. Taproot leaves out the first one.
    let key = XOnlyPublicKey::from_slice(&group_key[1..])?;

    // Taproot keys have to be adjusted ("tweaked"), which locks out hidden ways to
    // spend. Key setup has already done that, so it must not be done twice.
    Ok(Address::p2tr_tweaked(
        TweakedPublicKey::dangerous_assume_tweaked(key),
        Network::Regtest,
    ))
}

#[cfg(test)]
mod tests {
    use bitcoin::{
        Amount, OutPoint, TxOut,
        secp256k1::{Message, Secp256k1},
    };

    use super::*;
    use crate::{payment::Coin, wallet::Wallet};

    /// Doesn't need a node: checks the signature the way Bitcoin would
    #[test]
    fn jifya_signature_is_valid_on_bitcoin() {
        smol::block_on(async {
            // Half of all keys need an extra step in Taproot, so try several
            for _ in 0..8 {
                let group = Group::new(2, &["amina", "baraka", "neema"]).await.unwrap();
                let coin = Coin {
                    id: OutPoint::null(),
                    output: TxOut {
                        value: Amount::from_sat(100_000),
                        script_pubkey: group.address().script_pubkey(),
                    },
                };
                let payment =
                    Payment::new(coin, Wallet::new().address(), 50_000, group.address()).unwrap();

                let signature = group.approve(&payment, &["amina", "neema"]).await.unwrap();

                // The last 32 bytes of a Taproot script are its key
                let script = group.address().script_pubkey();
                let key = XOnlyPublicKey::from_slice(&script.as_bytes()[2..]).unwrap();
                Secp256k1::new()
                    .verify_schnorr(
                        &signature,
                        &Message::from_digest(payment.hash().unwrap()),
                        &key,
                    )
                    .unwrap();
            }
        });
    }
}
