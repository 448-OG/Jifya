//! Runs whole key setups and signings between simulated members.
//!
//! Every test has its own relay, and the tests play the part of the relay when
//! they collect answers and hand them back to the members.

use std::collections::HashSet;

use async_dup::Arc;
use async_lock::Mutex;
use frost_dkg_types::{
    AsymmetricKeypairBytes, Byte32Array, EphemeralClientDeviceKeypair, FrostCredentialSeed,
    FrostDkgState, FrostMessageEnvelope, FrostMessageSigners, FrostOpsError, FrostSigningEvent,
    FrostSigningEventInfo, FrostSigningEventState, MinMaxParticipants, ReceivedEventAcks,
    ReceivedSignatureShares, SldTld, Tai64NTimestamp, round1,
};
use frost_ed25519::Ed25519Sha512;

use crate::{
    memory::{ClientMemNetwork, ClientStorage, RemoteServer},
    sanity_checks::FrostEd25519DkgHandler,
};

const NAMES: [&str; 5] = ["amina", "baraka", "neema", "juma", "zawadi"];

struct Group {
    server: Arc<Mutex<RemoteServer>>,
    sld_tld: SldTld,
    members: Vec<FrostEd25519DkgHandler>,
}

impl Group {
    /// Everyone has joined, but nobody has sent a round 1 package yet
    async fn joined(min: u16, max: u16) -> Self {
        let server = RemoteServer::shared(MinMaxParticipants { min, max });
        let sld_tld = SldTld::new("example.com", Byte32Array::default()).unwrap();
        let mut members = Vec::new();

        for name in &NAMES[..max as usize] {
            let member = FrostEd25519DkgHandler::init(
                Ed25519Sha512,
                ClientStorage::init().await.unwrap(),
                ClientMemNetwork::init(&server).await.unwrap(),
            )
            .await
            .unwrap();

            member.set_new_sld_tld(sld_tld.clone()).await.unwrap();
            member
                .set_credential(&sld_tld, Self::seed(name))
                .await
                .unwrap();
            member.set_dkg_participants(&sld_tld).await.unwrap();

            members.push(member);
        }

        Self {
            server,
            sld_tld,
            members,
        }
    }

    /// A group that has finished its key setup
    async fn ready(min: u16, max: u16) -> Self {
        let group = Self::joined(min, max).await;

        group.broadcast_round1().await;
        for member in &group.members {
            let (state, invalid) = member
                .receive_round1_dkg_broadcast(&group.sld_tld)
                .await
                .unwrap();
            assert_eq!((state, invalid.len()), (FrostDkgState::Round2, 0));
        }

        for member in &group.members {
            member.round2_dkg_unicast(&group.sld_tld).await.unwrap();
        }
        for member in &group.members {
            let (state, invalid) = member.receive_round2_unicast(&group.sld_tld).await.unwrap();
            assert_eq!((state, invalid.len()), (FrostDkgState::Part3, 0));
        }

        for member in &group.members {
            member.finalize(&group.sld_tld).await.unwrap();
        }

        group
    }

    fn seed(name: &str) -> FrostCredentialSeed {
        FrostCredentialSeed::new_with_username::<Ed25519Sha512>(name).unwrap()
    }

    async fn broadcast_round1(&self) {
        for member in &self.members {
            member.round1_dkg_broadcast(&self.sld_tld).await.unwrap();
        }
    }

    fn event(&self, message: &str) -> FrostSigningEvent {
        let signers = NAMES[..self.members.len()]
            .iter()
            .map(|name| Self::seed(name))
            .collect();

        FrostSigningEvent::new(FrostMessageSigners(signers), self.sld_tld.clone())
            .unwrap()
            .add_metadata(message.as_bytes().to_vec())
            .unwrap()
    }

    /// Sends the event to the first `accept` members as it is. The others get a
    /// copy that was changed on the way, so their phones refuse it.
    async fn ask(&self, event: &FrostSigningEvent, accept: usize) {
        for (index, member) in self.members.iter().enumerate() {
            let event = if index < accept {
                event.clone()
            } else {
                self.break_hash(event)
            };

            member
                .receive_signing_event(self.sld_tld.clone(), event)
                .await
                .unwrap();
        }
    }

    /// The same event, but the hash that comes with it is wrong
    fn break_hash(&self, event: &FrostSigningEvent) -> FrostSigningEvent {
        let mut bytes = bitcode::encode(event);
        let claimed = event.claimed_event_hash();
        let position = bytes
            .windows(32)
            .position(|window| window == claimed.as_bytes())
            .unwrap();
        bytes[position] ^= 1;

        bitcode::decode(&bytes).unwrap()
    }

    async fn acks(&self, event: &FrostSigningEvent) -> ReceivedEventAcks {
        ReceivedEventAcks {
            compiled_at: Tai64NTimestamp::now(),
            state: FrostSigningEventState::Signal,
            sld_tld: self.sld_tld.to_storage_key(),
            store_key: event.to_storage_key(),
            acks: self.server.lock().await.acks.clone(),
        }
    }

    async fn shares(&self, event: &FrostSigningEvent) -> ReceivedSignatureShares {
        ReceivedSignatureShares {
            compiled_at: Tai64NTimestamp::now(),
            event_key: event.to_storage_key(),
            shares: self.server.lock().await.shares.clone(),
        }
    }

    async fn stored(&self, member: usize, event: &FrostSigningEvent) -> FrostSigningEventInfo {
        self.members[member].storage().read().await.events[&event.to_storage_key().0].clone()
    }

    /// Checks the finished signature the way an outsider would, using nothing
    /// but the group key
    async fn assert_signed(&self, event: &FrostSigningEvent) {
        for (index, member) in self.members.iter().enumerate() {
            let stored = self.stored(index, event).await;
            let signature = stored
                .signature
                .unwrap()
                .decode::<Ed25519Sha512>()
                .unwrap()
                .serialize()
                .unwrap();
            let group_key = member
                .get_finalized_public_package(&self.sld_tld)
                .await
                .unwrap()
                .to_frost::<Ed25519Sha512>()
                .unwrap()
                .verifying_key()
                .serialize()
                .unwrap();

            assert_eq!(stored.event.get_state(), FrostSigningEventState::Aggregate);

            // An ordinary Ed25519 library, which knows nothing about FROST
            ed25519_dalek::VerifyingKey::from_bytes(&group_key.try_into().unwrap())
                .unwrap()
                .verify_strict(
                    event.event_hash().as_bytes(),
                    &ed25519_dalek::Signature::from_slice(&signature).unwrap(),
                )
                .unwrap();
        }
    }
}

async fn sign(min: u16, max: u16, accept: usize) {
    let group = Group::ready(min, max).await;
    let event = group.event("Pay for the roof repairs");

    group.ask(&event, accept).await;

    let acks = group.acks(&event).await;
    for (index, member) in group.members.iter().enumerate() {
        let (updated, errors) = member.receive_signal_acks(acks.clone()).await.unwrap();

        assert_eq!(errors, Vec::<String>::new());
        assert_eq!(updated.get_state(), FrostSigningEventState::Round2);
        assert_eq!(updated.accepted().len(), accept);

        // One-time nonces must be gone once they have been used
        assert!(group.stored(index, &event).await.nonces.is_none());
    }

    let shares = group.shares(&event).await;
    assert_eq!(shares.shares.len(), accept);

    for member in &group.members {
        member
            .process_round2_signature_shares(group.sld_tld.clone(), shares.clone())
            .await
            .unwrap();
    }

    group.assert_signed(&event).await;
    assert_eq!(group.server.lock().await.finalized.len(), max as usize);
}

#[test]
fn everyone_signs() {
    smol::block_on(sign(2, 3, 3));
}

#[test]
fn enough_members_sign_and_the_rest_refuse() {
    smol::block_on(async {
        sign(2, 3, 2).await;
        sign(3, 5, 3).await;
        // Three of the five refuse here, but two are still enough
        sign(2, 5, 2).await;
    });
}

#[test]
fn too_few_members_agree() {
    smol::block_on(async {
        let group = Group::ready(3, 5).await;
        let event = group.event("Pay for the roof repairs");

        group.ask(&event, 2).await;

        let acks = group.acks(&event).await;
        for member in &group.members {
            let (updated, _) = member.receive_signal_acks(acks.clone()).await.unwrap();
            assert_eq!(updated.get_state(), FrostSigningEventState::Rejected);
        }

        assert!(group.server.lock().await.shares.is_empty());
    });
}

#[test]
fn one_member_cannot_answer_twice() {
    smol::block_on(async {
        let group = Group::ready(2, 3).await;
        let event = group.event("Pay for the roof repairs");

        // Only Amina agrees, but the relay says she agreed twice
        group.members[0]
            .receive_signing_event(group.sld_tld.clone(), event.clone())
            .await
            .unwrap();
        let keypair = group.members[0]
            .get_signing_keypair(&group.sld_tld)
            .await
            .unwrap();
        let mut acks = group.acks(&event).await;
        let again = acks.acks[0]
            .clone()
            .add_note("me again")
            .build(keypair)
            .unwrap();
        acks.acks.push(again);

        let (updated, errors) = group.members[0].receive_signal_acks(acks).await.unwrap();

        assert_eq!(updated.accepted().len(), 1);
        assert_eq!(updated.get_state(), FrostSigningEventState::Signal);
        assert_eq!(errors.len(), 1);
        assert!(group.server.lock().await.shares.is_empty());
    });
}

#[test]
fn a_changed_signature_share_is_refused() {
    smol::block_on(async {
        let group = Group::ready(2, 2).await;
        let event = group.event("Pay for the roof repairs");

        group.ask(&event, 2).await;
        let acks = group.acks(&event).await;
        for member in &group.members {
            member.receive_signal_acks(acks.clone()).await.unwrap();
        }

        // The relay swaps the two shares but leaves the rest of the message alone
        let mut shares = group.shares(&event).await;
        let first = shares.shares[0].signature_share.clone();
        shares.shares[0].signature_share = shares.shares[1].signature_share.clone();
        shares.shares[1].signature_share = first;

        assert_eq!(
            group.members[0]
                .process_round2_signature_shares(group.sld_tld.clone(), shares)
                .await
                .unwrap_err(),
            FrostOpsError::InsufficientSigners {
                threshold: 2,
                num_of_signers: 0
            }
        );

        // Nothing was lost, so it still works with the real shares
        let shares = group.shares(&event).await;
        for member in &group.members {
            member
                .process_round2_signature_shares(group.sld_tld.clone(), shares.clone())
                .await
                .unwrap();
        }
        group.assert_signed(&event).await;
    });
}

#[test]
fn key_setup_waits_for_people_who_are_away() {
    smol::block_on(async {
        let group = Group::joined(2, 3).await;
        let (amina, baraka, neema) = (&group.members[0], &group.members[1], &group.members[2]);

        // Neema's phone is off. The others keep checking and sending again.
        for _ in 0..3 {
            amina.round1_dkg_broadcast(&group.sld_tld).await.unwrap();
            baraka.round1_dkg_broadcast(&group.sld_tld).await.unwrap();

            for member in [amina, baraka] {
                let (state, invalid) = member
                    .receive_round1_dkg_broadcast(&group.sld_tld)
                    .await
                    .unwrap();
                assert_eq!((state, invalid.len()), (FrostDkgState::Round1, 0));
            }
        }

        // She's back
        neema.round1_dkg_broadcast(&group.sld_tld).await.unwrap();
        for member in &group.members {
            let (state, _) = member
                .receive_round1_dkg_broadcast(&group.sld_tld)
                .await
                .unwrap();
            assert_eq!(state, FrostDkgState::Round2);
        }

        // Round 2 arrives one member at a time, and some of it twice
        for (index, sender) in group.members.iter().enumerate() {
            sender.round2_dkg_unicast(&group.sld_tld).await.unwrap();
            sender.round2_dkg_unicast(&group.sld_tld).await.unwrap();

            for member in &group.members {
                if member.get_state(&group.sld_tld).await.unwrap() == FrostDkgState::Round2 {
                    member.receive_round2_unicast(&group.sld_tld).await.unwrap();
                }
            }

            if index < 1 {
                assert_eq!(
                    amina.get_state(&group.sld_tld).await.unwrap(),
                    FrostDkgState::Round2
                );
            }
        }

        let mut group_keys = HashSet::new();
        for member in &group.members {
            assert_eq!(
                member.finalize(&group.sld_tld).await.unwrap(),
                FrostDkgState::Finalized
            );
            group_keys.insert(
                member
                    .get_finalized_public_package(&group.sld_tld)
                    .await
                    .unwrap()
                    .verifying_key_base58::<Ed25519Sha512>()
                    .unwrap(),
            );
        }
        assert_eq!(group_keys.len(), 1);
    });
}

#[test]
fn a_relay_cannot_swap_keys_in_round1() {
    smol::block_on(async {
        let group = Group::joined(2, 2).await;
        group.broadcast_round1().await;

        // The relay puts its own encryption key in Baraka's message, so that it
        // could read what Amina sends him in round 2
        {
            let relay_key = EphemeralClientDeviceKeypair::new().unwrap().verifying_key;
            let mut server = group.server.lock().await;
            server.round1_dkg_messages = server
                .round1_dkg_messages
                .iter()
                .map(|envelope| {
                    let real = &envelope.sender_static_verifying_key().0;
                    let mut bytes = bitcode::encode(envelope);
                    let position = bytes
                        .windows(real.len())
                        .position(|window| window == real.as_slice())
                        .unwrap();
                    bytes[position..position + real.len()].copy_from_slice(&relay_key.0);

                    bitcode::decode(&bytes).unwrap()
                })
                .collect();
        }

        let (state, invalid) = group.members[0]
            .receive_round1_dkg_broadcast(&group.sld_tld)
            .await
            .unwrap();

        assert_eq!(state, FrostDkgState::Round1);
        assert!(!invalid.is_empty());
        assert!(
            invalid
                .iter()
                .all(|(_, error)| error == &FrostOpsError::InvalidEnvelopeSignature)
        );
    });
}

#[test]
fn two_different_packages_from_one_member_are_noticed() {
    smol::block_on(async {
        let group = Group::joined(2, 3).await;
        group.broadcast_round1().await;

        // A second package that claims to come from Baraka, from another device
        let baraka = Group::seed("baraka");
        let (_, package) = frost_ed25519::keys::dkg::part1(
            baraka.frost_identifier::<Ed25519Sha512>().unwrap(),
            3,
            2,
            rand::rngs::OsRng,
        )
        .unwrap();
        let fake = FrostMessageEnvelope::new_broadcast(baraka)
            .set_sld_tld("example.com")
            .generate_empty_he_outputs(
                EphemeralClientDeviceKeypair::new().unwrap().verifying_key,
                &round1::Round1PackageBytes::parse(&package).unwrap(),
            )
            .unwrap()
            .sign(&AsymmetricKeypairBytes::new().unwrap())
            .unwrap();
        group.server.lock().await.round1_dkg_messages.insert(fake);

        let (_, invalid) = group.members[0]
            .receive_round1_dkg_broadcast(&group.sld_tld)
            .await
            .unwrap();

        assert_eq!(invalid.len(), 1);
        assert_eq!(
            invalid[0].1,
            FrostOpsError::ConflictingPackages("baraka".to_string())
        );
    });
}

#[test]
fn round2_has_to_come_from_the_same_phone_as_round1() {
    smol::block_on(async {
        let group = Group::joined(2, 2).await;
        group.broadcast_round1().await;
        for member in &group.members {
            member
                .receive_round1_dkg_broadcast(&group.sld_tld)
                .await
                .unwrap();
        }
        group.members[1]
            .round2_dkg_unicast(&group.sld_tld)
            .await
            .unwrap();

        // Someone signs Baraka's round 2 message again with another device key
        let other_phone = AsymmetricKeypairBytes::new().unwrap();
        let amina = Group::seed("amina");
        {
            let mut server = group.server.lock().await;
            let signed_again = server.round2_dkg_messages[&amina]
                .iter()
                .map(|envelope| envelope.clone().sign(&other_phone).unwrap())
                .collect();
            server.round2_dkg_messages.insert(amina, signed_again);
        }

        let (state, invalid) = group.members[0]
            .receive_round2_unicast(&group.sld_tld)
            .await
            .unwrap();

        assert_eq!(state, FrostDkgState::Round2);
        assert_eq!(
            invalid[0].1,
            FrostOpsError::DeviceKeyMismatch("baraka".to_string())
        );
    });
}

#[test]
fn messages_stay_small() {
    smol::block_on(async {
        let group = Group::ready(3, 5).await;
        let server = group.server.lock().await;

        let size = |envelope: &FrostMessageEnvelope| bitcode::encode(envelope).len();
        let round1 = server.round1_dkg_messages.iter().map(size).max().unwrap();
        let round2 = server
            .round2_dkg_messages
            .values()
            .flatten()
            .map(size)
            .max()
            .unwrap();

        println!("Largest round 1 envelope: {round1} bytes, round 2: {round2} bytes");
        assert!(round1 <= 420 && round2 <= 350);
    });
}
