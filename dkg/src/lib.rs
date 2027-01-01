mod keys;
pub use keys::*;

mod storage;
pub use storage::*;

mod channel;
pub use channel::*;

mod signing;

#[cfg(any(test, feature = "memory"))]
pub mod memory;

#[cfg(test)]
mod flow_tests;

#[cfg(test)]
mod sanity_checks {
    use frost_dkg_types::{
        Byte32Array, FrostCredentialSeed, FrostDkgState, MinMaxParticipants, SldTld,
    };
    use frost_ed25519::Ed25519Sha512;

    use crate::{
        DkgStateHandler,
        memory::{ClientMemNetwork, ClientStorage, RemoteServer, SharedStorage},
    };

    pub(crate) type FrostEd25519DkgHandler =
        DkgStateHandler<Ed25519Sha512, SharedStorage, ClientMemNetwork>;

    #[test]
    fn module() {
        smol::block_on(async move {
            let server = RemoteServer::shared(MinMaxParticipants { min: 2, max: 3 });

            let party1_storage = ClientStorage::init().await.unwrap();
            let party2_storage = ClientStorage::init().await.unwrap();
            let party3_storage = ClientStorage::init().await.unwrap();

            let party1_channel = ClientMemNetwork::init(&server).await.unwrap();
            let party2_channel = ClientMemNetwork::init(&server).await.unwrap();
            let party3_channel = ClientMemNetwork::init(&server).await.unwrap();

            let party1 = FrostEd25519DkgHandler::init(
                frost_ed25519::Ed25519Sha512,
                party1_storage,
                party1_channel,
            )
            .await
            .unwrap();
            let party2 = FrostEd25519DkgHandler::init(
                frost_ed25519::Ed25519Sha512,
                party2_storage,
                party2_channel,
            )
            .await
            .unwrap();
            let party3 = FrostEd25519DkgHandler::init(
                frost_ed25519::Ed25519Sha512,
                party3_storage,
                party3_channel,
            )
            .await
            .unwrap();

            let sld_tld =
                SldTld::new(&server.lock().await.organization, Byte32Array::default()).unwrap();

            {
                // Init SLD-TLD
                party1.set_new_sld_tld(sld_tld.clone()).await.unwrap();
                party2.set_new_sld_tld(sld_tld.clone()).await.unwrap();
                party3.set_new_sld_tld(sld_tld.clone()).await.unwrap();
            }

            let mut state = party1.get_state(&sld_tld).await.unwrap();

            {
                if state != FrostDkgState::InitCredentials {
                    panic!("Expected `FrostDkgState::InitCredentials` state");
                }

                let party1_id = "foo";
                let party2_id = "bar";
                let party3_id = "maa";

                let party1_credential =
                    FrostCredentialSeed::new_with_email_strict::<Ed25519Sha512>(
                        party1_id,
                        sld_tld.checked(),
                    )
                    .unwrap();
                let party2_credential =
                    FrostCredentialSeed::new_with_email_strict::<Ed25519Sha512>(
                        party2_id,
                        sld_tld.checked(),
                    )
                    .unwrap();
                let party3_credential =
                    FrostCredentialSeed::new_with_email_strict::<Ed25519Sha512>(
                        party3_id,
                        sld_tld.checked(),
                    )
                    .unwrap();

                assert!(
                    party1_credential != party2_credential
                        && party1_credential != party3_credential
                );
                assert!(
                    party2_credential != party1_credential
                        && party2_credential != party3_credential
                );
                assert!(
                    party3_credential != party1_credential
                        && party3_credential != party2_credential
                );

                party1
                    .set_credential(&sld_tld, party1_credential)
                    .await
                    .unwrap();

                party2
                    .set_credential(&sld_tld, party2_credential)
                    .await
                    .unwrap();

                party3
                    .set_credential(&sld_tld, party3_credential)
                    .await
                    .unwrap();
            }

            {
                // Fetch min max participants
                let party1_min_max = party1.set_dkg_participants(&sld_tld).await.unwrap();
                let party2_min_max = party2.set_dkg_participants(&sld_tld).await.unwrap();
                let party3_min_max = party3.set_dkg_participants(&sld_tld).await.unwrap();

                assert!(party1_min_max == FrostDkgState::Round1);
                assert!(party1_min_max == party2_min_max && party1_min_max == party3_min_max);
            }

            {
                // Perform round 1 broadcast
                party1.round1_dkg_broadcast(&sld_tld).await.unwrap();
                party2.round1_dkg_broadcast(&sld_tld).await.unwrap();
                party3.round1_dkg_broadcast(&sld_tld).await.unwrap();

                let (party1_inner_state, party1_round1_invalid_packages) =
                    party1.receive_round1_dkg_broadcast(&sld_tld).await.unwrap();
                let (party2_inner_state, party2_round1_invalid_packages) =
                    party2.receive_round1_dkg_broadcast(&sld_tld).await.unwrap();
                let (party3_inner_state, party3_round1_invalid_packages) =
                    party3.receive_round1_dkg_broadcast(&sld_tld).await.unwrap();

                assert!(party1_round1_invalid_packages.is_empty());
                assert!(party2_round1_invalid_packages.is_empty());
                assert!(party3_round1_invalid_packages.is_empty());
                assert_eq!(
                    party1_inner_state == party2_inner_state,
                    party1_inner_state == party3_inner_state
                );

                state = party1_inner_state;
            }

            if state != FrostDkgState::Round2 {
                panic!("Expected Round 2")
            }

            {
                // Perform round2 narrowcast
                party1.round2_dkg_unicast(&sld_tld).await.unwrap();
                party2.round2_dkg_unicast(&sld_tld).await.unwrap();
                party3.round2_dkg_unicast(&sld_tld).await.unwrap();

                let (party1_receive_round2, party1_invalid) =
                    party1.receive_round2_unicast(&sld_tld).await.unwrap();
                let (party2_receive_round2, party2_invalid) =
                    party2.receive_round2_unicast(&sld_tld).await.unwrap();
                let (party3_receive_round2, party3_invalid) =
                    party3.receive_round2_unicast(&sld_tld).await.unwrap();

                assert!(party1_receive_round2 == FrostDkgState::Part3);
                assert!(party2_receive_round2 == FrostDkgState::Part3);
                assert!(party3_receive_round2 == FrostDkgState::Part3);

                assert!(party1_invalid.is_empty());
                assert!(party2_invalid.is_empty());
                assert!(party3_invalid.is_empty());
            }

            {
                // Finalize DKG
                let party1_finalized = party1.finalize(&sld_tld).await.unwrap();
                let party2_finalized = party2.finalize(&sld_tld).await.unwrap();
                let party3_finalized = party3.finalize(&sld_tld).await.unwrap();

                assert!(party1_finalized == FrostDkgState::Finalized);
                assert!(party2_finalized == FrostDkgState::Finalized);
                assert!(party3_finalized == FrostDkgState::Finalized);
            }

            // Check validity
            let (party1_key_package, party1_public_package) =
                party1.get_finalized_packages(&sld_tld).await.unwrap();
            let (party2_key_package, party2_public_package) =
                party2.get_finalized_packages(&sld_tld).await.unwrap();
            let (party3_key_package, party3_public_package) =
                party3.get_finalized_packages(&sld_tld).await.unwrap();

            {
                assert_ne!(party1_key_package, party2_key_package);
                assert_ne!(party1_key_package, party3_key_package);
                assert_ne!(party2_key_package, party1_key_package);
                assert_ne!(party2_key_package, party3_key_package);
                assert_ne!(party3_key_package, party2_key_package);
                assert_ne!(party3_key_package, party1_key_package);

                assert_eq!(party1_public_package, party2_public_package);
                assert_eq!(party1_public_package, party3_public_package);
                assert_eq!(party2_public_package, party3_public_package);

                let party1_base58_private = party1_key_package
                    .verifying_key_base58::<frost_ed25519::Ed25519Sha512>()
                    .unwrap();
                let party2_base58_private = party2_key_package
                    .verifying_key_base58::<frost_ed25519::Ed25519Sha512>()
                    .unwrap();
                let party3_base58_private = party3_key_package
                    .verifying_key_base58::<frost_ed25519::Ed25519Sha512>()
                    .unwrap();
                assert_eq!(
                    party1_base58_private == party2_base58_private,
                    party1_base58_private == party3_base58_private
                );

                let party1_base58_public = party1_public_package
                    .verifying_key_base58::<frost_ed25519::Ed25519Sha512>()
                    .unwrap();
                let party2_base58_public = party2_public_package
                    .verifying_key_base58::<frost_ed25519::Ed25519Sha512>()
                    .unwrap();
                let party3_base58_public = party3_public_package
                    .verifying_key_base58::<frost_ed25519::Ed25519Sha512>()
                    .unwrap();

                assert_eq!(
                    party1_base58_public == party2_base58_public,
                    party1_base58_public == party3_base58_public
                );

                assert_eq!(party1_base58_private, party1_base58_public);
                assert_eq!(party2_base58_private, party2_base58_public);
                assert_eq!(party3_base58_private, party3_base58_public);
            }

            {
                // Test asymmetric keypair signing ops
                let party1_akp = party1.get_signing_keypair(&sld_tld).await.unwrap();
                let party2_akp = party2.get_signing_keypair(&sld_tld).await.unwrap();
                let party3_akp = party3.get_signing_keypair(&sld_tld).await.unwrap();

                assert!(party1_akp.signing_key() != party2_akp.signing_key());
                assert!(party1_akp.signing_key() != party3_akp.signing_key());
                assert!(party2_akp.signing_key() != party1_akp.signing_key());
                assert!(party2_akp.signing_key() != party3_akp.signing_key());
                assert!(party3_akp.signing_key() != party1_akp.signing_key());
                assert!(party3_akp.signing_key() != party2_akp.signing_key());

                // Everyone ends up with the same list, and it includes themselves
                let mut expected = vec![
                    (
                        party1.credential_seed(&sld_tld).await.unwrap().unwrap(),
                        party1_akp.verifying_key_encodable(),
                    ),
                    (
                        party2.credential_seed(&sld_tld).await.unwrap().unwrap(),
                        party2_akp.verifying_key_encodable(),
                    ),
                    (
                        party3.credential_seed(&sld_tld).await.unwrap().unwrap(),
                        party3_akp.verifying_key_encodable(),
                    ),
                ];
                expected.sort();

                for party in [&party1, &party2, &party3] {
                    assert_eq!(party.get_participants(&sld_tld).await.unwrap().0, expected);
                }
            }
        })
    }
}
