# Jifya design notes

This is the long version, for people who want the details. Start with the [README](../README.md) if you're new here.

Most of what follows is a plan, not a description of finished code. The README says what works today. Names such as `treasury-core` are working titles.

---

## 1. Introduction

Most groups that hold money together still trust one person with the keys. Think of a club treasurer, a small DAO, a family that shares savings, or a co-op paying its suppliers. That treasurer holds the bank login or the seed phrase, and everyone else hopes they stay honest, stay healthy and don't lose their phone. Crypto multisig wallets were supposed to fix this. In practice they ask every member to buy a hardware wallet, keep a recovery phrase somewhere safe, and learn a new tool for each blockchain. Most people never get past that point.

This project takes a different route. It uses **FROST**, a threshold signature scheme. A group of people jointly creates a single public key, and no one, at any point, holds the matching private key. Each member keeps only a *share*. To move money, some agreed number of members (say 3 of 5) each produce a partial signature with their share. The partial signatures combine into one ordinary-looking signature. To the blockchain or payment network it looks as if a single key signed. Inside the group, no single phone, person or server could have done it alone.

The bet behind this design is simple: **the phone people already carry is good enough to be one of those members.** Modern phones have secure hardware, get regular updates and are always with their owner. Add a peer-to-peer app that handles the hard parts automatically (key generation, signing rounds, recovery when someone loses a phone), and a shared treasury becomes something a group of friends can set up in five minutes by scanning each other's QR codes.

**What a treasury holds.** Bitcoin is the base layer and the unit everything is measured in. On top of it, a community can hold any *Bitcoin-backed asset*: one that others issue, such as Cashu ecash, or one it issues itself on its own small network. Jifya has no list of blessed assets. It gives communities a safe way to choose, and always shows what an asset is worth in Bitcoin and who holds the Bitcoin behind it.

Three ideas run through the rest of this document:

1. **Two kinds of keys, kept separate.** Every *device* has an identity key that never leaves the device, and that is encrypted by its secure hardware. It answers the question "is this message really from Alice's phone?". Every *member* has a FROST share. The shares answer "has the group agreed to spend this money?". Stealing one kind of key does not give you the other.
2. **Network-neutral, through sandboxed extensions.** The core knows nothing about any particular network, not even Bitcoin. Each network is supported by a WebAssembly extension (`wasm32-wasip2`). The extension says what to ask for, reads payments, fills in what the user sees, and works out exactly what must be signed. The group has to approve an extension before it can run.
3. **No seed phrases.** If a member loses their device, a threshold of the other members can help them rebuild their share on a new device. Nobody ever writes down 24 words.

The rest of the document covers how each part works, where the sharp edges are, and what we are deliberately leaving out of the first version.

---

## 2. Goals and non-goals

### Goals

- Support for Bitcoin and for any Bitcoin-backed asset a community chooses, or makes, without putting any of them in the core.
- Every asset is shown with its value in Bitcoin and with who holds the Bitcoin behind it.
- A FROST treasury library that is generic over `frost-ed25519`, `frost-secp256k1-tr` (x-only Schnorr with key tweaking), `frost-secp256k1` (plain secp256k1 Schnorr) and `frost-p256`, built on `frost-core`, with room for a post-quantum scheme later.
- Mobile-first clients (Android, iOS) and desktop clients (Linux, macOS, Windows), all with equal rights in the network.
- Fully peer-to-peer operation, with an optional, *untrusted* server variant for groups that want better delivery and availability.
- Payment forms, parsing, display and sighash computation through group-approved `wasm32-wasip2` extensions.
- Recovery without seed phrases, using the repairable threshold scheme.
- Clear security tiers, so a book club and a company with a seven-figure reserve can use the same software with different settings.
- ESP32 devices that join a group as full members, with their own share, network connection, screen and camera.
- A path to external signers (USB devices) behind a single signer abstraction.

### Non-goals (for v1)

- Custody of fiat accounts at banks that offer no API for signed instructions.
- Anonymity at the network level. Members know each other. We protect message contents and limit metadata, but we are not trying to be Tor.
- Assets with nothing behind them. The interface requires every asset to say how it relates to Bitcoin.
- Guaranteeing someone else's promise. If a mint or an operator holds the Bitcoin, Jifya can't change that. It can only make it plain.
- Creating or running a community's network. We provide the treasury, the approvals and the extension interface.
- Networks where the group would have to be one party inside someone else's joint signature, for example in a two-party payment channel. See section 5.2.
- Weighted thresholds (one person holding two shares) in v1. FROST allows it, but it makes the UX and the recovery rules more complicated.

---

## 3. Vocabulary

| Term | Meaning in this document |
|---|---|
| **Group** | One FROST key: a ciphersuite, a threshold `t`, `n` members and the shared verifying key. A treasury can contain several groups (for example one per network). |
| **Member** | A person with a username who holds exactly one FROST share in a group. |
| **Device** | A phone, computer or embedded board running the client. In v1 a member has exactly one active device per group. |
| **Device Identity Key (DIK)** | An Ed25519 key created on the device, encrypted at rest by a key in its secure hardware, and used to sign envelopes. |
| **Transport key** | An X25519 key used for Noise handshakes, certified by the DIK. |
| **Envelope** | The signed wrapper around every protocol message: DKG packages, commitments, signature shares, roster updates, extension approvals. |
| **Roster** | The signed list mapping usernames → FROST identifiers → current device keys for a group. |
| **Share / KeyPackage** | The member's secret signing share, plus public data. This is the only truly secret FROST material. |
| **PublicKeyPackage** | The group verifying key and every member's verifying share. Public. |
| **Bitcoin-backed asset** | A unit whose issuer keeps Bitcoin and promises to redeem the unit for it at a set rate. |
| **Reserve** | The Bitcoin kept behind an asset. |
| **Extension** | A signed package that teaches Jifya one network. It holds a reader and a connector, each a `wasm32-wasip2` component that implements a WIT world from section 9. |
| **Coordinator** | Whichever member runs a signing session. A role, not a privileged node. |

---

## 4. System overview

```
┌───────────────────────────────────────────────────────────────────┐
│                         Client (any device)                       │
│                                                                   │
│  ┌──────────────┐   ┌─────────────────┐   ┌────────────────────┐  │
│  │  UI (native  │◄──┤  Treasury core  ├──►│ Extension host     │  │
│  │  or Tauri)   │   │  (Rust)         │   │ (wasmtime, WASI p2)│  │
│  └──────────────┘   │                 │   │  • reader          │  │
│                     │  • group state  │   │  • connector       │  │
│                     │  • DKG / sign   │   │  • backup-provider │  │
│                     │  • roster       │   └────────────────────┘  │
│                     │  • policy       │                           │
│                     └──┬──────────┬───┘                           │
│                        │          │                               │
│           ┌────────────▼──┐   ┌───▼─────────────────┐             │
│           │ Signer backend│   │ Transport           │             │
│           │ (software /   │   │ Noise sessions,     │             │
│           │  ESP32 / USB) │   │ mailbox, push hints │             │
│           └───────┬───────┘   └───┬─────────────────┘             │
│                   │               │                               │
│           ┌───────▼───────┐       │                               │
│           │ Secure HW     │       │                               │
│           │ (StrongBox,   │       │                               │
│           │  Secure       │       │                               │
│           │  Enclave, TPM)│       │                               │
│           └───────────────┘       │                               │
└───────────────────────────────────┼───────────────────────────────┘
                                    │
                 peers directly, or via untrusted mailbox relays
```

The **treasury core** is one Rust crate tree, shared across all clients. Mobile apps reach it through UniFFI bindings (Kotlin and Swift). The desktop app is a Tauri shell, or a native UI later. The ESP32 firmware runs the same core as a full member. Smaller devices that can only sign use a `no_std` subset with just the signer backend.

Crate layout we're aiming for:

```
treasury-core/          # group state machine, roster, policy, envelopes (no I/O)
treasury-frost/         # generic FROST wrapper over frost-core ciphersuites
treasury-transport/     # Noise sessions, mailbox protocol, peer discovery
treasury-extensions/    # wasmtime host, WIT bindings, approval checks
treasury-store/         # encrypted local storage, backup tiers
treasury-signer/        # SignerBackend trait + software/embedded/USB impls
treasury-ffi/           # UniFFI surface for Android/iOS
apps/desktop, apps/android, apps/ios, firmware/esp32
```

---

## 5. Cryptographic core: generic FROST

### 5.1 Making the library generic

`frost-core` already does the heavy lifting: every ciphersuite crate is `frost_core` specialized to a `Ciphersuite` type. Our job is to stop the ciphersuite from leaking into the rest of the app, because the app must handle groups on different curves side by side.

The pattern that has worked well:

```rust
/// Internal code is generic over C.
pub struct Group<C: frost_core::Ciphersuite> {
    pub id: GroupId,
    pub params: GroupParams,              // t, n, chain binding, policy
    pub roster: Roster,                   // username -> Identifier<C> -> device keys
    pub public: frost_core::keys::PublicKeyPackage<C>,
    pub share: Option<SealedKeyPackage>,  // encrypted at rest; see §10
}

/// The boundary the rest of the app sees: an enum, so storage,
/// FFI and the network layer never need to be generic.
pub enum AnyGroup {
    Ed25519(Group<frost_ed25519::Ed25519Sha512>),
    Secp256k1Tr(Group<frost_secp256k1_tr::Secp256K1Sha256TR>),
    Secp256k1(Group<frost_secp256k1::Secp256K1Sha256>),
    P256(Group<frost_p256::P256Sha256>),
}
```

All the protocol logic (DKG state machine, signing state machine, repair) is written once against `C: Ciphersuite`. `AnyGroup` dispatches with a macro. The wire format tags every envelope with a `suite_id` byte so that a P-256 commitment can never be fed into an Ed25519 session. Each ciphersuite's context string also guards against this, but we want the error to show up early and clearly.

Things that differ per ciphersuite and need a small trait of our own on top of `Ciphersuite`:

- **Key tweaking.** Some networks require the group key to be tweaked, for example with a commitment to alternative spending scripts, and the same tweak has to be applied when signing. `frost-secp256k1-tr` does this for Bitcoin's own Taproot rules, starting from a script merkle root. A network based on Bitcoin may use the same construction with its own hash tag, and that helper would give the wrong key there. Our signing API therefore takes the finished 32-byte tweak from the extension and applies it, including the x-only parity rules.
- **Verifying-key encoding expected by the network** (x-only 32 bytes for the `-tr` suite, compressed SEC1 for other secp256k1 and P-256 uses, 32-byte Edwards point for Ed25519).
- **Address derivation.** This belongs to the extension, not to the core. The core only exports the encoded key.

### 5.2 Which ciphersuite reaches which network

This table is the honest version of "works with anything":

| Ciphersuite | Signature produced | Works directly with | Doesn't work directly with |
|---|---|---|---|
| `frost-secp256k1-tr` | x-only Schnorr over secp256k1 (BIP 340), with key tweaking | Bitcoin Taproot, Cashu ecash locked to a key (NUT-11), and any other network that checks BIP 340 signatures | Accounts or outputs that accept only ECDSA |
| `frost-secp256k1` | Schnorr over secp256k1 with the RFC 9591 hash, **not** BIP 340 | Smart contract accounts written to check it; custom protocols | Networks that need BIP 340 (use `-tr`); ECDSA-only accounts |
| `frost-ed25519` | Standard Ed25519 (RFC 8032 compatible) | Networks whose accounts check plain Ed25519, including a community's own | Networks that expect hierarchical (HD) keys derived from one master key |
| `frost-p256` | Schnorr over P-256 | Systems where we control the verifier: custodians, internal approvals, enterprise integrations | Anything that expects ECDSA P-256: WebAuthn, passkeys, most HSM-backed systems, and the P-256 checks built into some smart contract chains |

FROST makes **Schnorr** signatures. Using the same curve isn't enough: "secp256k1" and "P-256" on a network's feature list usually mean ECDSA, which needs different threshold protocols that Jifya doesn't include.

**Does a network fit?** We don't keep a list of supported networks. We check these questions instead, and so can a community that is choosing or designing one:

| How the network lets you move money | Fit |
|---|---|
| It checks a BIP 340 signature by one key | Direct. Bitcoin and Cashu's locked ecash both work this way |
| It checks one of the other signatures in the table above | Direct, with that ciphersuite |
| Every coin or note has its own key | Possible. Each key has to be derived from the group key |
| It accepts only ECDSA | Not directly. If it has smart contracts, a contract can check the group's Schnorr signature |
| The owner must sign *jointly* with someone else | Not with FROST alone. Putting a group inside another joint signature needs a nested scheme such as Iceberg (ePrint 2026/1757), which is new research |

For a community that designs its own network, the simplest choice is to accept a BIP 340 signature from the group key. It then shares a key setup with Bitcoin.

**Who holds the Bitcoin.** Threshold signing controls who can *ask* a network to move an asset. It doesn't change who can move the Bitcoin behind it. Every extension has to declare one of `only-the-group`, `federation`, `mint` or `operator`. The app shows it when the group approves the extension and on every payment screen. For curated extensions, reviewers check that the declaration is true.

**One key setup, separate keys.** A group key belongs to one ciphersuite. Networks that share a ciphersuite can share a key setup, but they must not share a key. Otherwise a bad Cashu extension could hand the group a "message" that is really the hash of a Bitcoin transaction. So each network gets its own key:

```
network_tweak = H("jifya/v1/network-key", group_key, network_id)
network_key   = group_key + network_tweak * G
```

Extensions only ever see `network_key`, and the core adds `network_tweak` to every signature it makes for them. All four ciphersuites hash the public key into the signature, so a signature made for one network key isn't valid under another. The tweak uses the network's id and not the extension's hash, so updating an extension doesn't move the money. This derivation needs a cryptographer's review before anyone relies on it.

A treasury that uses networks with different ciphersuites has one group per ciphersuite, all with the same members. The UI shows them as one treasury.

### 5.3 Identifiers and usernames

`frost-core` identifiers are scalars of the ciphersuite's field, not a fixed-width integer. You can build one from a `u16` (`Identifier::try_from(n)`) or hash arbitrary bytes into one (`Identifier::derive(&[u8])`).

We use `derive`, with domain separation:

```rust
let id = Identifier::<C>::derive(
    &[b"treasury/v1/id", group_id.as_bytes(), username_canonical.as_bytes()].concat()
)?;
```

Why derive rather than hand out numbers:

- Anyone can recompute the identifier from the group id and username, so there is no allocator to agree on and no race when two people join at once.
- The username is cryptographically tied to the identifier. The identifier feeds into every Lagrange coefficient and into the binding-factor computation in every signing round, so a signature share produced under one identity cannot be replayed as another member's.
- The group id is mixed in, so the same username gets unrelated identifiers in different groups.

Username canonicalization (NFKC, lowercase, a restricted character set) happens *before* hashing and is fixed by protocol version. Changing it later would change identifiers.

**A note on "making the username part of the signed message".** The message that FROST signs has to be *exactly* the bytes the network will verify, such as the network's transaction signing hash or serialized message. Add anything to it and the network rejects the signature. So the username binding is done in three other places, which together give the property we want:

1. In the FROST math itself, through the identifier, as described above.
2. In the **signing session transcript**. Every round-1 and round-2 envelope signs over `(group_id, session_id, username, identifier, sighash, extension_hash, proposal_hash)`, so a member's approval is recorded against a specific username and transaction.
3. In the **roster**, which every member signs at the end of DKG and which maps username → identifier → device key.

Result: an attacker with a stolen device key can send envelopes that look like they came from Alice. But without Alice's signing share they cannot produce a valid share, and without `t` shares they cannot produce a group signature. The device key gives you a voice in the conversation, not a vote.

### 5.4 Post-quantum signatures

Schnorr signatures on elliptic curves, FROST included, can be broken by a large enough quantum computer. Where things stand in December 2026:

- Bitcoin hasn't adopted a post-quantum signature. BIP 360 (Pay-to-Merkle-Root) is a draft. It removes the exposed public key from Taproot-style outputs, but it doesn't choose a signature scheme.
- Several schemes are being discussed, both lattice-based (ML-DSA) and hash-based.
- Threshold ML-DSA is recent. The first practical scheme supports up to 6 parties (ePrint 2026/013), and newer work aims for larger groups (ePrint 2025/1163). Hash-based signatures are much harder to split between people, so Bitcoin's choice matters a lot to us.

What this means for the design:

1. **FROST shares can't be converted.** A new scheme needs a new key setup, followed by a migration (section 8.1). The migration wizard is our upgrade path, not an extra.
2. **Nothing outside `treasury-frost` may assume FROST.** `AnyGroup` is the boundary. A post-quantum scheme becomes a new variant with its own rounds and messages, so the number of rounds and the message sizes mustn't be fixed anywhere else.
3. **Every message is tagged** with its suite, so old and new keys can exist side by side while a group moves.
4. **Extensions name the scheme they need.** A new scheme is a new `scheme` value and a new version of the interface. Old extensions keep working.
5. **Limits may shrink.** Group size limits belong to the ciphersuite, not to the app. The 1,000-member limit is for FROST.
6. **The rest needs replacing too.** Device keys (Ed25519) and message encryption (X25519) have the same weakness. Encryption is the more urgent one, because someone can record round 2 packages today and open them later, so a hybrid post-quantum HPKE should come before post-quantum signing.

---

## 6. Device identity

### 6.1 The device identity key

Each install creates a **Device Identity Key (DIK)**: an Ed25519 key pair that belongs to that phone and is left out of backups. A new phone means a new DIK, and the group finds out (section 6.3).

Many phones can't hold an Ed25519 key inside their strongest hardware. Android StrongBox and the iPhone Secure Enclave support P-256 but not Ed25519. So the DIK is not *stored in* secure hardware. It is *locked by* it:

1. The secure hardware creates a wrapping key that can't be taken out.
2. The DIK is encrypted with that wrapping key before it is written to disk.
3. When the app needs to sign, it decrypts the DIK into protected memory, uses it, and wipes it.

| Platform | What locks the DIK |
|---|---|
| Android with StrongBox | AES key in StrongBox |
| Android without StrongBox | AES key in the Keystore, usually held in the TEE |
| iPhone and iPad | Secure Enclave key, through the Keychain |
| macOS (Apple silicon or T2) | Secure Enclave key, through the Keychain |
| Windows and Linux with TPM 2.0 | Key sealed by the TPM |
| Desktop without secure hardware | OS keychain, shown to the group as a "software device" |
| ESP32 | Key derived by the HMAC peripheral from an eFuse key |

This keeps one signature algorithm on every platform. The cost is that the DIK is in memory for a moment while it signs, so spyware on an unlocked phone could copy it. The DIK can't approve a payment, and the threshold still protects the money.

The DIK never touches the network handshake directly. Noise wants X25519 (section 11), so each device also creates an **X25519 transport key** in software and has the DIK sign a short certificate for it (`transport_pub, created_at, expires_at`). Rotating the transport key is cheap and needs no human involvement. Rotating the DIK is an identity event.

### 6.2 Envelopes

Everything a device sends is an envelope:

```rust
pub struct Envelope {
    pub version: u8,
    pub suite_id: u8,               // FROST ciphersuite, or 0 for non-FROST messages
    pub group_id: GroupId,
    pub session_id: Option<SessionId>,
    pub sender_username: Username,
    pub sender_identifier: Vec<u8>, // serialized Identifier<C>
    pub kind: EnvelopeKind,         // Dkg1, Dkg2, Commit, SigShare, Proposal, Roster, ExtensionApproval, Repair...
    pub seq: u64,                   // per-sender, per-group monotonic counter
    pub body: Vec<u8>,              // canonical encoding (postcard or CBOR deterministic)
    pub dik_alg: DikAlg,
    pub dik_pub: Vec<u8>,
    pub sig: Vec<u8>,               // DIK signature over a domain-separated hash of all fields above
}
```

Rules:

- The signature covers a hash of every field above it. Use BLAKE3 or SHA-256 with a domain tag, and keep the choice fixed for each protocol version.
- `seq` prevents replays and lets peers spot missing messages.
- The envelope is signed *and* sent over an encrypted channel. The signature gives non-repudiation inside the group, so we know who approved what. The channel gives confidentiality. Some bodies, such as DKG round-2 packages, are also encrypted end-to-end to the recipient, because they may pass through relays.

### 6.3 First contact and device changes

**First contact** works like Signal's safety-number check. Alice shows a QR code, Bob scans it, and the QR carries Alice's username, DIK public key, transport certificate and a short-lived invite token. If they're not in the same room, Alice sends a deep link over any messenger instead (section 8.1). Then they compare a short verification phrase over a call. The client records *how* each contact was verified (in person, by video call, or via a link only), and the roster shows that next to each member.

**Device change.** Bob gets a new phone. The new phone has a new DIK. Bob's old phone may be gone, so we can't count on it to vouch for the new one. The flow:

1. Bob's new device announces `DeviceRotation { username, new_dik, reason }`.
2. Every peer shows a prominent "Bob's device changed" warning, the way Signal shows a changed safety number.
3. The new DIK is accepted into the roster only after `t` other members (or `n-1`, depending on policy) sign a `RosterUpdate` approving it. Each of them is encouraged to verify Bob out of band first.
4. A cooldown (24h by default for high-value groups) runs before the new device can take part in signing. During the cooldown any member can veto. This is the main defence against someone hijacking a member's identity through social engineering.
5. If Bob's old device is still alive, it can sign the rotation itself, which skips the cooldown.

A device rotation does **not** give Bob his share back. That's a separate step (section 10.3), and it's deliberately gated behind the approved roster update.

---

## 7. Group lifecycle

```
 invite ──► DKG (all n take part) ──► roster signed ──► ACTIVE ──► sign / repair / rotate devices
                                                       │
                                                       └──► MIGRATING ──► new group ACTIVE ──► old group RETIRED
```

### 7.1 Creating a group

The initiator chooses a ciphersuite (usually picked for them by the network extension), `t`, `n`, the policy tier (section 12) and the initial extension set. They then invite members.

### 7.2 Invites and deep links

An invite payload looks like this:

```
InvitePayload {
  v: 1,
  group_id, suite_id, t, n,
  initiator: { username, dik_alg, dik_pub, transport_cert },
  relay_hints: [ ... ],      // optional mailbox addresses
  invite_secret: [u8; 16],   // single-use, expires
  expires_at,
}
```

It is encoded as deterministic CBOR, then **base64url without padding**, and wrapped in a URL:

```
treasury://join/<base64url>                        (custom scheme)
https://join.<your-domain>/#<base64url>            (universal link / app link; payload stays in the fragment, so it never reaches a server)
```

QR codes should use the alphanumeric mode where possible for density. If they need more room, bech32m with an `invite1` prefix gives an all-uppercase alphanumeric form and a checksum. That's useful when people read codes aloud, but base64url is fine for links.

The invite secret proves the joiner had the invite. It is **not** what authenticates them. Authentication comes from the out-of-band DIK check, so a leaked link only lets an attacker *ask* to join, and members still see an unverified device.

### 7.3 DKG

We use the `frost-core` DKG (`keys::dkg::part1/part2/part3`). All `n` members must take part, but they don't have to be online together. Messages wait in a mailbox, as they would in a group chat, so a setup can take minutes or days.

Requirements the DKG imposes, which we have to meet:

- **Round-1 packages must be broadcast consistently.** Every member has to receive the *same* round-1 package from every other member. If a malicious member sends different commitments to different people, the result can be a broken or attacker-influenced key. `frost-core` assumes you provide this guarantee. We do it with an **echo round**: after collecting round-1 packages, each member signs and sends `hash(sorted round-1 packages)`. Part 2 doesn't proceed until all `n` echoes match.
- **Round-2 packages must be confidential and authenticated** point-to-point. Each one is encrypted to the recipient's transport key (HPKE-style X25519 + ChaCha20-Poly1305 with BLAKE2s/BLAKE3 for the KDF), placed inside a DIK-signed envelope, and sent over Noise. This way a mailbox relay sees only ciphertext.
- **Abort on any inconsistency**, and show *who* misbehaved where possible. `frost-core` reports culprits on a bad round-2 share.

The flow on a phone:

1. Members accept the invite. The app shows "Waiting for 3 of 5 members…".
2. When all `n` have joined and been verified, any member can tap Start. Each phone does its part when it can. On Android the work runs in a **foreground service** with a visible notification. On iOS it runs while the app is open, or as a continued processing task on iOS 26 and later (see section 13.3).
3. Part 1 → echo → part 2 → part 3 run without any more taps. Each phone saves its state after every step, encrypted, and carries on when the next messages arrive.
4. Every member displays the resulting group key fingerprint as a short word list and an identicon. Members compare these visually, which catches DKG-layer bugs and attacks that the echo round somehow missed.
5. Every member signs the final **roster** (usernames, identifiers, DIKs, the `PublicKeyPackage` hash, policy, approved extension hashes). The group becomes ACTIVE only when all `n` roster signatures are present.

There is no automatic timeout. The app shows who the group is waiting for, and members can cancel. A cancelled setup, or one that fails a check, starts again from part 1 with fresh randomness. Its old state is deleted and never reused.

### 7.4 Signing

```
Proposal ──► each member independently parses & computes sighash vian extension
         ──► member approves (biometric) ──► round 1 commitment
         ──► coordinator builds SigningPackage once t commitments are in
         ──► round 2 signature shares ──► aggregate ──► verify ──► broadcast via connector
```

The key steps in more detail:

1. **Proposal.** Any member creates a proposal: the raw unsigned transaction (or a partially signed transaction format), the network extension id and hash, plus any context the reader needs. On some networks, for example, the signing hash commits to the amount and locking script of every input being spent, so that previous-output data must be included.
2. **Independent verification.** *Every* approving device runs the approved reader on the raw transaction itself. It renders the UI from the reader's output and computes the sighash locally. A device never trusts a sighash computed by the proposer or coordinator. This is the most important rule in the signing design: **what you see is computed from the same bytes as what you sign, on your own device.**
3. **Approval.** The member reviews the screen and confirms with biometrics or a PIN. That unlocks the hardware-wrapped share (section 10.1).
4. **Round 1.** The device generates nonces and commitments (`round1::commit`). It holds the nonces **in memory only**, bound to this session id, and never writes them to disk. If the app is killed, the commitment is abandoned and a new one is made. Nonce reuse is the one way to lose a share through signing, and we design so it cannot happen, even at the cost of extra round trips.
5. **Coordination.** The proposer is the default coordinator, but any member can take over. Once `t` commitments arrive, the coordinator builds the `SigningPackage` and sends it out. Before signing, each signer checks that the package's message equals *its own* locally computed sighash and that the commitment set includes its own commitment unchanged.
6. **Round 2 and aggregation.** Signers send shares back, and the coordinator aggregates with cheater detection on. The result is verified against the group key *before* broadcast.
7. **Unresponsive signers.** If someone commits but never sends their share, the coordinator retries with a different subset of `t` and *fresh* commitments for everyone. This is the ROAST idea in simplified form. With small groups a simple retry policy is enough. Large groups can get proper ROAST later.

Policy hooks run before step 3: spending limits per period, allowlisted destinations, time locks ("transactions over X wait 48h"), and stricter thresholds for large amounts. Two caveats apply. A threshold baked into FROST can't change per transaction, so "stricter threshold" means *social* policy that honest clients enforce. And for real enforcement it means a separate higher-threshold group, or network-level scripts (script-based spending conditions, contract wallets).

---

## 8. Membership changes

### 8.1 Migration to a new group (the v1 approach)

To add or remove members, or to change `t`:

1. Run a fresh DKG with the new roster, producing group B.
2. The old group A signs transactions sending all assets to group B's addresses. This needs `t` approvals under A's rules.
3. When group A shows a zero balance on every connected network, it is marked RETIRED. Its shares are deleted after a grace period.

This approach is network-agnostic, simple to reason about, and removes old members' shares from the picture completely. Its costs: transaction fees, a new address that counterparties must learn, and a short window where assets are in flight. The migration wizard handles the bookkeeping. It produces a "migration plan" with one transfer per asset and tracks confirmations.

### 8.2 Share refresh (later)

`frost-core` includes a `refresh` module that re-randomizes shares *without changing the group key*. It can also drop participants. Refresh keeps the same address, which matters for things like donation pages or payment channels. Two caveats:

- Adding new members while keeping the same key isn't directly supported in a clean way. Migration stays the answer for growth.
- After a refresh that removes someone, their *old* share is useless only if the remaining members actually delete their old shares. A removed member who colludes with enough members who kept old shares could still sign with the old key, and since the key didn't change, that still controls the funds. With migration, that risk is gone once the funds have moved.

Recommendation: migration for every roster change in v1. Offer refresh as an option for "same people, fresh shares" hygiene, for example on a yearly schedule or after a device scare.

---

## 9. Extensions (`wasm32-wasip2`)

### 9.1 Why components

Building networks into the core would mean a new release of the most sensitive code every time a network changes. Extensions keep those changes out of it.

`wasm32-wasip2` and the component model give us typed interfaces (WIT), capability-based sandboxing and one binary that runs on every desktop and mobile host. An extension gets only the imports the host chooses to link, which is exactly the property we want for code that sits between a user and their money.

Host runtime: **wasmtime**, with fuel metering and memory limits per call. On iOS, JIT is not allowed for App Store apps, so we run wasmtime's Pulley interpreter. Plan for interpreted performance on iOS: readers are small, so this is fine.

One trap: components built with a language's standard library often import WASI interfaces such as clocks and files, even if they never use them. The host links those to versions that always fail for a reader, and the review of a curated extension checks that nothing depends on them.

### 9.2 The interface

There are three worlds, with deliberately different capabilities. A network extension is a `network-reader` plus a `network-connector`. A `backup-provider` is separate and has nothing to do with networks.

This definition has been checked with `wasm-tools`. No extension has been built against it yet.

```wit
package jifya:extension@0.1.0;

interface types {
  /// The kinds of signature a group key can make. A post-quantum kind would be
  /// added here in a new version of the interface.
  enum scheme { secp256k1-bip340, secp256k1-rfc9591, ed25519, p256 }

  /// Who can move or lose the Bitcoin behind this balance.
  enum holder { only-the-group, federation, mint, operator }

  /// What one unit is worth in sats, as a decimal string. No floats.
  variant bitcoin-value {
    is-bitcoin,
    fixed-by-issuer(string),                           // "1" for ecash counted in sats
    agreed-by-group,                                   // the core reads the rate from the roster
  }

  record asset { network: string, id: string, symbol: string, decimals: u8, value: bitcoin-value }
  record amount { asset: asset, value: string }        // decimal string, no floats

  record network-info {
    id: string,                                        // for example "bitcoin" or "cashu"
    name: string,
    schemes: list<scheme>,
    assets: list<asset>,
    holder: holder,
    holder-note: string,                               // shown before the group agrees
  }

  record backing-report {
    issued: string,                                    // in units of the asset
    reserve-sats: string,
    evidence: string,                                  // where anyone can check it
  }

  /// One line of a screen. The app draws it, the extension only fills it in.
  variant ui-element {
    section(string),
    field(tuple<string, string>),                      // label, value
    amount(amount),
    address(tuple<string, string>),                    // label, address or invoice
    warning(string),
    danger(string),                                    // red, needs a second confirmation
    raw-hex(tuple<string, list<u8>>),                  // hidden until opened
  }

  /// One box of the "New payment" form.
  variant field-kind { text, amount(list<asset>), address, invoice, choice(list<string>) }
  record form-field { id: string, label: string, kind: field-kind, required: bool }
  record form-value { id: string, value: string }

  record sign-request {
    scheme: scheme,
    message: list<u8>,                                 // exactly what the network will check
    tweak: option<list<u8>>,                           // extra key tweak, such as Taproot's
  }

  record parsed-payment {
    summary: list<ui-element>,
    details: list<ui-element>,
    to-sign: list<sign-request>,
    risk-flags: list<string>,
  }
}

/// Runs on every approving device. Gets no network, clock, files or randomness.
interface reader {
  use types.{network-info, form-field, form-value, parsed-payment};

  info: func() -> network-info;
  derive-address: func(group-key: list<u8>, params: list<u8>) -> result<string, string>;
  payment-form: func() -> list<form-field>;
  /// Only the member who asks for the payment runs this. The app passes in any
  /// randomness that the network needs.
  build: func(values: list<form-value>, context: list<u8>, group-key: list<u8>, entropy: list<u8>) -> result<list<u8>, string>;
  parse: func(raw: list<u8>, context: list<u8>, group-key: list<u8>) -> result<parsed-payment, string>;
  finalize: func(raw: list<u8>, signatures: list<list<u8>>) -> result<list<u8>, string>;
}

/// Talks to the outside world. Never sees key shares or the approval screens.
interface connector {
  use types.{amount, backing-report};

  balances: func(address: string) -> result<list<amount>, string>;
  /// Whatever the reader needs, such as the coins being spent or a mint's keys.
  fetch-context: func(request: list<u8>) -> result<list<u8>, string>;
  submit: func(finished: list<u8>) -> result<string, string>;
  status: func(id: string) -> result<string, string>;
  /// How much of an asset has been handed out and how much Bitcoin is behind it.
  /// Returns none when the network has no way to check.
  backing: func(asset-id: string) -> result<option<backing-report>, string>;
}

/// Stores blobs that the app has already encrypted.
interface backup {
  put: func(key: string, blob: list<u8>) -> result<_, string>;
  get: func(key: string) -> result<list<u8>, string>;
}

world network-reader {
  export reader;
}

world network-connector {
  import wasi:http/outgoing-handler@0.2.0;
  export connector;
}

world backup-provider {
  import wasi:http/outgoing-handler@0.2.0;
  export backup;
}
```

Design notes:

- **The reader is pure and deterministic.** It runs on every approver's device, and all of them must agree on what to sign. If two devices get different answers from the same bytes, signing aborts loudly.
- **Reader and connector are separate on purpose.** The connector can lie about balances or fee rates, but it can't change what you see or what you sign. The worst it can do is refuse to submit a payment, or feed the reader bad context. On networks whose signing hash commits to the inputs being spent, bad context makes the signature invalid, so the payment fails rather than doing something you didn't approve. Where a network doesn't have that property, the extension must show a warning.
- **The UI is declarative data, not HTML.** Extensions return `ui-element`s and `form-field`s that each client renders natively. That keeps them from drawing fake "Approve" buttons or hiding text. `danger` elements force a second confirmation. WIT has no recursive types, so a screen is a flat list and `section` starts a new part of it.
- **The core draws the important lines itself.** The network's name, who holds the Bitcoin, the value in Bitcoin, and which members have approved never come from the reader's output for a payment.
- **Every asset has a value in Bitcoin.** There's no option for "none", so an asset that isn't tied to Bitcoin can't be described. See section 9.5.
- **`build` is only a convenience.** One member runs it to create the payment. Everyone else checks the result with `parse`, so a mistake or a trick in `build` shows up on every other screen.
- **The core checks every `sign-request`.** The scheme has to be one that the extension declared and the group approved. The core then adds the network tweak from section 5.2.
- **Backup providers only ever see ciphertext.** The host encrypts before calling `put` (section 10).

### 9.3 Gating and approval

An extension is identified by the BLAKE3 hash of its package, which covers both components. A group's roster lists the approved hashes, the network id each one may act for, and what it declared about its value in Bitcoin and who holds it. An extension runs inside a group only if its hash is in that list.

- **Curated extensions** are signed by the project's release key. The roster can approve them with the normal policy (for example `t` member signatures).
- **Community or custom extensions** need **all `n` members** to sign an `ExtensionApproval` envelope naming the exact hash. The client shows the source URL, the reproducible-build attestation if one exists, and a clear "nobody has checked this code" warning.
- Updating an extension means a new hash, so a new approval. Groups can pin versions forever. A changed answer about value, or about who holds the Bitcoin, is shown as a warning.
- Two approved extensions can't act for the same network id at once.
- Optionally, approval can be signed by the **group key itself** (a FROST signature over the extension hash). That gives a single compact proof which a server variant or a hardware signer can check without knowing the roster.

### 9.4 What about small devices?

An ESP32 can't run wasmtime comfortably, and it shouldn't have to. An ESP32 member has readers built into its firmware for the networks it supports, starting with Bitcoin. It reads the raw payment, works out what to sign and shows the result on its own screen, just as a phone does. It never signs a hash that another member worked out, and it refuses payments for networks it doesn't know.

The firmware readers should come from the same Rust code as the extensions, compiled in instead of loaded. Test vectors shared by both make sure they always agree.

Groups that use other networks need enough phone members to reach the threshold without their ESP32s. The app should warn about this before it turns on a network that some members can't read.

For devices that can only sign, the phone or desktop runs the reader and sends a **compact summary** alongside the hash: destination, amount, fee. This is weaker, because the device has to trust the summary. Ledger and Trezor parse on the device for the same reason.

### 9.5 Value, backing and a community's own asset

**Value in Bitcoin.** Every amount on screen is shown twice: in the asset's own unit, and in Bitcoin. Where the second number comes from depends on the asset:

| | Who sets the rate | Example |
|---|---|---|
| `is-bitcoin` | Nobody. It is Bitcoin | 0.0125 BTC |
| `fixed-by-issuer` | Whoever issues it | Cashu ecash in sats: 1 unit = 1 sat, so 100,000,000 units = 1 BTC |
| `agreed-by-group` | The members, by approving it | Soko: 1 unit = 100 sats, so 1,000,000 units = 1 BTC |

Members can't change the rate of an asset that someone else issues. Agreeing that 1 sat of ecash is "worth" 2 sats doesn't make the mint pay out twice as much.

An agreed rate is stored in the roster as a whole number of sats for a whole number of units, and changing it takes the same approvals as a payment. Conversions round down, and the exact amount in the asset's own unit is always the one that is signed. If a payment was already waiting when the rate changed, members have to look at it and approve it again.

**Backing.** The rate is a promise. The reserve is what makes it true. When the connector can report both, the app shows them side by side:

```
backed = reserve_sats / (issued * sats_per_unit)
```

Below 100% the app warns before every payment. When the connector returns `none`, the app says that nobody can check the backing, and doesn't show a green tick. A connector can lie about this, so an extension should point to evidence that members can check for themselves.

**A community's own network.** A community can run its own small network and use its Jifya treasury as the reserve:

```
Bitcoin held by the group key          (the reserve)
        │
        │  enough members approve
        ▼
units issued on the community's network, at the agreed rate
```

What the community has to provide:

1. **A network that accepts the group's signature** (section 5.2). It can be as simple as a shared ledger or its own ecash mint.
2. **An extension** with a reader and a connector for it.
3. **Rules for issuing.** New units should need a signature from the group key, and the network should refuse to issue without one. If a server can create units by itself, the server is the real issuer, whatever the group approves.
4. **A way to redeem.** Handing units back releases Bitcoin from the reserve, again with the group's approval.

What to be careful about:

- **Enough members can take the reserve.** The people who hold units may not all be members of the treasury group. They are trusting it, just as a group trusts a mint.
- **The reserve key and the issuing key are different network keys** (section 5.2), so the community network's extension can't spend the reserve.
- **The law.** Issuing something that others hold as money may be regulated. A community should get local advice before it does this in public.

### 9.6 Networks that need shared state

On-chain Bitcoin is easy in one way: the group key is enough to find and spend the money. Ecash isn't like that. A Cashu token is a piece of data, and if the group loses the data, it loses the money, key or no key.

So extensions like Cashu need a small shared notebook that every member keeps a copy of:

- The core stores it, encrypted, and sends changes as signed envelopes. The extension only decides what goes in it.
- Ecash must be **locked to the network key** from the moment it's created. If it isn't, whoever holds the data can spend it alone.
- When ecash is spent, the group's signature must cover the **outputs** as well as the inputs (`SIG_ALL` in NUT-11). Otherwise the member who sends the payment could swap in their own.
- A payment isn't finished until enough members have saved the new state.
- `backup-provider` matters more here, because key share repair doesn't bring back lost ecash.

The interface above doesn't cover this yet. We should add it when we build the Cashu extension, and not before, so that it fits a real case.

### 9.7 Getting extensions onto phones

App stores limit apps that download code. Apple's guideline 2.5.2 rules out downloading or running code that adds or changes features. So:

- On **iPhone**, curated extensions ship inside the app and are updated with it. The group still decides which ones to turn on. Community extensions aren't available there.
- On **Android**, the Google Play version should do the same until its rules on interpreted code have been checked. A version installed from outside the store can load community extensions.
- On **desktop**, both kinds can be loaded.

A group can only use a community extension if enough of its members are on devices that can load it.

---

## 10. Storage, backup and recovery

### 10.1 What is secret and what isn't

This is the area most likely to be misunderstood, so here it is spelled out:

| Item | Secret? | Notes |
|---|---|---|
| `PublicKeyPackage` (group key + all verifying shares) | No | Back up anywhere. Losing it is an inconvenience: any member can resend it. |
| Roster, policy, extension approvals | No (but integrity matters) | Signed. Back up anywhere. |
| Device Identity Key | Yes | Encrypted at rest by secure hardware. Never backed up, by design. |
| Transport key | Yes, low value | Regenerated freely. |
| **`KeyPackage` / signing share** | **Yes** | The only thing that can approve spending. |
| Signing nonces | Yes | Memory only, single use. |

The signing share can't live *inside* StrongBox or the Secure Enclave, because those chips can't run FROST arithmetic. Instead:

- The share is encrypted with an **AES-256-GCM wrapping key** held in secure hardware: StrongBox AES, or the Secure Enclave plus a Keychain key with `kSecAccessControlBiometryCurrentSet` or the equivalent.
- The wrapping key requires user authentication on each use (biometric or device PIN, with a short validity window so one confirmation covers both signing rounds).
- The share is decrypted into memory only for the duration of a signing round, then zeroized (`zeroize` crate, `Secret` wrappers).

So a compromised phone still loses its share to an attacker who can run code while the user authenticates. Secure hardware raises the bar a lot, but it isn't magic. That's exactly why the threshold exists.

### 10.2 Backup tiers

Groups pick a tier at creation. Each member can go stricter than the group default, but not looser.

**Tier 0: public state only (always on).** The `PublicKeyPackage`, roster and policy go into the platform's normal app backup (Google backup / iCloud). Restoring them gives you a read-only view of the treasury: balances, history, who's who. It cannot sign anything.

**Tier 1: cloud-escrowed share (convenience, low value).** For small groups who prefer convenience. The share is encrypted and stored in the platform's **end-to-end encrypted** store, not plain app backup:
- iOS: iCloud Keychain item with `kSecAttrSynchronizable`. This is end-to-end encrypted with the device passcode involved. With Advanced Data Protection it's stronger still.
- Android: Block Store with end-to-end encryption (which requires a screen lock), or Google Password Manager passkey-style sync.

Restore on a new phone of the same platform family brings the share back with no help from anyone. The honest trade-off: **the member's cloud account becomes part of the security boundary.** If `t` members are on Tier 1 and an attacker phishes `t` cloud accounts, the treasury falls. The client warns about this and the group policy can cap how many Tier-1 members a group may have (for example, at most `t-1`).

**Tier 2: no share backup, repair from the group (default).** Nothing secret leaves the device. Losing the device means repairing the share with help from `t` other members (section 10.3). This gives the "no seed phrase" experience without making any cloud provider a single point of failure.

**Tier 3: custom backup provider (critical ops).** Through a `backup-provider` extension: a company S3 bucket, a self-hosted server, an HSM, a safe-deposit USB key. The share is encrypted under a key derived from a separate backup secret, for example a hardware key or a passphrase held by the organization's security team. The extension never sees plaintext.

### 10.3 Recovery without a seed phrase: share repair

`frost-core` includes the **Repairable Threshold Scheme** (`keys::repairable::repair_share_part1/2/3`). With it, any `t` members can help a member who lost their share rebuild it. None of the helpers learns the lost share, and the group key doesn't change.

The flow:

1. Bob's new device completes the **device rotation** (section 6.3): roster update approved, cooldown passed.
2. Bob requests repair. The app picks `t` online helpers, or Bob chooses them.
3. Helpers each run `repair_share_part1` and send their per-helper deltas to the other helpers, encrypted end-to-end. They then run `part2` and send the result to Bob, over his *new* transport key as certified by his *new, roster-approved* DIK.
4. Bob runs `part3`, gets his signing share, and checks it against his verifying share in the `PublicKeyPackage`. That check is why Tier 0 backup matters: it lets Bob confirm the repair is correct without trusting the helpers.
5. The share is wrapped under the new device's hardware key. Done.

Each helper's app does this automatically after a single "Help Bob recover?" confirmation, in the same way as DKG.

Rules that keep repair from becoming an attack path:

- Repair is only possible to a DIK that the roster already approved. Otherwise the attack is simply "pretend to be Bob, get his share".
- The cooldown and veto from section 6.3 apply.
- If fewer than `t` members remain, repair is impossible, and so is spending. Groups should choose `t` and `n` with that in mind: the app recommends `n ≥ t + 2` so that two losses are survivable.

---

## 11. Networking

### 11.1 Signal or Noise?

Using the Signal protocol through **libsignal** has two practical problems:

- libsignal is **AGPL-3.0**. That's compatible with an open-source AGPL app. It rules out a proprietary or permissively licensed client, and it affects the server variant.
- Signal publishes libsignal mainly for its own clients. It isn't on crates.io as a supported general-purpose library, and the API changes with Signal's needs. Using it means vendoring and tracking a moving target.

So the default is **Noise**, plus a small amount of our own design to cover what Signal gives you for free:

- **Handshake:** `Noise_XX_25519_ChaChaPoly_BLAKE2s` for first contact. `Noise_IK_25519_ChaChaPoly_BLAKE2s` once the peer's static key is known from the roster. Static keys are the X25519 transport keys, each certified by a DIK.
- **Library:** `snow` (Rust) is mature and widely used.
- **Asynchronous delivery:** Noise is a live-session protocol, so for offline peers we add a **mailbox** layer. Messages are encrypted to the recipient's transport key with HPKE-style one-shot encryption, then stored with a relay until the recipient comes online. We accept that this gives weaker forward secrecy for queued messages than Signal's double ratchet. To compensate, transport keys rotate often (weekly by default), and queued messages are short-lived protocol messages, not long conversations.
- If we later want ratcheting for async messages, the cleanest path is **MLS** (RFC 9420, the `openmls` crate, MIT-licensed). It fits groups naturally and gives forward secrecy and post-compromise security. This is a good v2 candidate.

Signal the *app* still has a role. Deep-link invites sent over Signal work fine: the app is just a delivery channel for the QR payload.

### 11.2 Transport and discovery

- **libp2p** (QUIC + TCP, with Noise already integrated) gives us NAT traversal (DCUtR hole punching), relays (circuit relay v2) and mDNS for same-network discovery. That's a lot of machinery, but writing NAT traversal by hand isn't a good use of time.
- Peers find each other via addresses in the roster, mDNS on local networks, and **mailbox relays**.
- A **mailbox relay** is any always-on node: a member's desktop, a Raspberry Pi at someone's home, or the optional server. Relays see only ciphertext plus routing metadata (recipient transport key hash, size, timing). Any member can run one, and a group can list several for redundancy.

### 11.3 Mobile reality: notifications

Phones can't keep long-lived connections in the background. To wake an app reliably you need **APNs on iOS** and **FCM on Android**, and both require a server that holds a push credential. A pure peer-to-peer design can't send a push notification by itself.

Options, from most to least decentralized:

1. **No push.** The app syncs when opened, and an Android foreground service is optional. Works, but "please approve this payment" can sit unseen for hours.
2. **UnifiedPush on Android** (user-chosen distributor, for example a self-hosted ntfy). This gives decentralized push for Android users who want it.
3. **A minimal push relay** that we or the group operates. It receives `{push_token, opaque_wakeup}` and forwards it. The wake-up carries no content: it says only "you have mail at your mailbox". The relay learns that *someone* wanted to wake *some device*, and nothing else.

v1 ships options 1 and 3, with option 2 on Android. The push relay is part of the "server variant" (section 15) but is useful even for otherwise peer-to-peer groups.

---

## 12. Security tiers and policy

Groups choose one tier. It sets defaults across the system:

| | **Casual** | **Standard** | **Critical** |
|---|---|---|---|
| Example | Friends' trip fund | Community org, small DAO | Company reserve, large DAO |
| Device requirements | Any, software allowed | Hardware-backed DIK (TEE+) | Attested StrongBox / Secure Enclave / TPM / dedicated signer |
| Share backup | Tier 1 allowed for all | Tier 1 for at most `t-1` members | Tier 2 or 3 only |
| Device rotation | `t` approvals, no cooldown | `t` approvals, 24h cooldown | `n-1` approvals, 72h cooldown |
| Extensions | Curated | Curated | Curated, pinned versions |
| Large-tx delay | none | optional | required above limit |
| Recommended `t`/`n` | 2/4 | 3/5 | 4/7 or higher |

These are *client-enforced social policies* except where they coincide with cryptography (the threshold) or with network rules (time locks in network scripts or smart contracts). The document is honest about this in the UI too: "Your group agreed to a 48h delay on large payments. Honest apps enforce it; a member running modified software could ignore it, but they'd still need `t` signatures."

---

## 13. Clients

### 13.1 Common core

The core is all Rust. UniFFI generates the Kotlin and Swift bindings. The core is a pure state machine: you give it events (received envelopes, user actions, timer ticks) and it returns effects (envelopes to send, UI updates, storage writes). That makes it easy to test, easy to fuzz and identical on every platform.

### 13.2 Android

- Secure hardware: Keystore with `setIsStrongBoxBacked(true)` where available, with fallback to the TEE. Key attestation is checked locally and shared with peers.
- Protocol steps (DKG, signing rounds, repair helping) happen in a **foreground service** of type `dataSync`, or a better-fitting type as Android's rules allow. Apps that target Android 15 or later get 6 hours of this in every 24, so the service does one step, saves, and stops. It starts again when a message arrives.
- App Links (`https://` verified domain) plus a custom scheme for invites.

### 13.3 iOS

- Secure Enclave for the DIK. Keychain with biometric access control for the share wrapping key.
- **iOS does not allow arbitrary long-running background work.** Every step is short and saved, so the app can be stopped between any two of them. On iOS 26 and later, a continued processing task can finish a step the user started, but the system may stop it early. A Live Activity shows progress. It does not keep the app running.
- Universal Links for invites. The payload goes in the URL fragment so the web server never sees it.

### 13.4 Desktop

- Tauri for v1. The core runs in the Rust process, and the webview only renders declarative UI.
- TPM 2.0 (Windows/Linux) or Secure Enclave (Mac) where available. Otherwise the device is flagged as a "software device".
- Desktops make natural mailbox relays and coordinators because they stay online.

---

## 14. Other devices

There are two kinds. A **member device**, such as an ESP32, is a full member of the group with its own username, device key, share and network connection. A **signer** is an accessory that keeps one member's share outside their phone.

Both do their FROST work through one trait, so the rest of the core doesn't care where a share lives:

```rust
pub trait SignerBackend<C: Ciphersuite> {
    fn device_info(&self) -> DeviceInfo;                // model, attestation, capabilities
    fn dkg_part1(&mut self, ctx: &DkgCtx) -> Result<dkg::round1::Package<C>>;
    fn dkg_part2(&mut self, ctx: &DkgCtx, r1: &BTreeMap<Identifier<C>, dkg::round1::Package<C>>)
        -> Result<BTreeMap<Identifier<C>, dkg::round2::Package<C>>>;
    fn dkg_part3(&mut self, ctx: &DkgCtx, /* ... */) -> Result<PublicKeyPackage<C>>;
    fn commit(&mut self, session: &SessionCtx) -> Result<round1::SigningCommitments<C>>;
    fn sign(&mut self, session: &SessionCtx, pkg: &SigningPackage<C>, summary: &TxSummary)
        -> Result<round2::SignatureShare<C>>;
    fn repair_help(&mut self, /* ... */) -> Result<Delta<C>>;
}
```

The share never crosses this boundary, so for an external device it never leaves the device. `TxSummary` is what a device with a screen shows before signing.

**ESP32 as a member.** The device runs the same core as a phone: group state, roster, DKG, signing and repair. It connects over Wi-Fi to the relay or straight to other members. It has a screen and a camera, so it verifies people by QR code in both directions, and buttons plus a PIN for approvals. In v1 it counts as one member with one share, exactly like a phone.

The target is the ESP32-S3 with 8 MB of PSRAM. The ESP32-S3-EYE board has the camera, screen and buttons we need. Useful security features are secure boot v2, flash encryption, eFuse-protected keys and the HMAC peripheral, which can derive a storage key the firmware itself can't read out. None of these is a certified secure element.

Points to settle:

- **Memory.** Round 1 packages from a very large group won't fit in RAM. They need to be checked one at a time as they arrive. Until that's measured, ESP32 members suit small groups.
- **Attack surface.** A device on Wi-Fi can be reached by attackers in a way an offline signer can't. Firmware updates must be signed, and the device should accept only envelopes from the roster.
- **Who is holding it.** A shared device has one vote. The group should agree who may use it, and the PIN enforces that.

**Raspberry Pi.** Good as an always-on mailbox relay and coordinator. Weak as a signer: there's no fused hardware root of trust, and the OP-TEE port for older Pis is meant for development, not production security. If a Pi signs, add a TPM 2.0 HAT and treat the device as Standard tier at best.

**USB hardware keys.** Fixed-function keys (YubiKey PIV/OpenPGP/FIDO2) can't run FROST. They only produce ordinary signatures with keys they hold. Two realistic paths:
- Use them as a **DIK or wrapping-key holder**: the share is encrypted under a key that the YubiKey's PIV ECDH or FIDO2 `hmac-secret` extension unlocks. That adds "something you have" to desktop signing without running FROST on the key.
- Run FROST on **programmable** devices: an existing hardware wallet's app platform, a JavaCard with a custom applet (P-256 is feasible because JavaCard has EC primitives; Ed25519 is harder), or open hardware such as an ESP32/RP2350 board. Keep this in the research backlog. The trait above is the integration point.

---

## 15. Server variant

Some groups want an always-on node. The server variant is the same core in headless mode, and it can play these roles:

- **Mailbox relay + push relay** (section 11): sees only ciphertext.
- **Coordinator**: assembles signing packages and retries with different subsets. It needs no share, and every signer checks its output independently.
- **Network watcher**: runs connectors, alerts on incoming funds and confirmations.
- **Optional member**: a server *can* hold a share, as a policy bot that automatically co-signs payments within rules. That makes it a real participant with real risk, and it is opt-in per group, never the default.

A server is never needed for safety. If it disappears, members fall back to direct peer-to-peer messaging and nobody loses funds. If it's malicious, the worst it can do is drop messages or leak metadata.

Licensing note: if the server variant ever embeds AGPL code (for example libsignal), running it as a network service triggers the AGPL source-availability obligation. Choosing Noise/MLS keeps this simpler.

---

## 16. Threat model (summary)

| Attacker has… | Can they move funds? | What they can do | Mitigation |
|---|---|---|---|
| One device's DIK (but not unlock) | No | Send forged-looking envelopes as that member; spam proposals | Envelopes don't carry signing power; rate limits; members notice |
| One fully compromised, unlocked device | No (if `t ≥ 2`) | Approve as that member; see treasury data | Threshold; per-tx policy; anomaly alerts |
| `t-1` member shares | No | — | That's the threshold |
| `t` member shares | **Yes** | Anything | Choose `t` wisely; Critical tier hardware; delays for large txs |
| `t` cloud accounts of Tier-1 members | **Yes** | Restore shares | Cap Tier-1 members at `t-1` (Standard+) |
| A malicious reader | Possibly, on its own network | Show one payment, sign another | All-`n` approval for custom extensions; hash pinning; independent parsing; cross-check between devices; separate key per network |
| A malicious connector | No | Lie about balances, block payments | Separated from the reader; multiple connectors |
| Whoever holds the Bitcoin behind an asset | **Yes, for that asset** | Lose, freeze or take the Bitcoin; issue more than it backs | Nothing in Jifya can stop it. Show who holds the Bitcoin and how much is there; suggest spending limits per asset; keep savings in Bitcoin |
| A malicious coordinator / server | No | Delay, drop, leak metadata | Signers verify `SigningPackage` locally; any member can coordinate |
| Social engineering of device rotation | Possibly, over time | Get a fake "Bob" approved, then repaired | Out-of-band verification, cooldown + veto, `n-1` approvals in Critical |
| Network attacker | No | Observe traffic timing | Noise encryption; relays see only ciphertext |
| Nonce reuse bug | **Yes** (that member's share) | Extract a share from two signatures | Nonces in memory only, session-bound, never persisted; fuzz the state machine |

---

## 17. Roadmap

**Phase 1: core**
- `frost-secp256k1-tr` next to the existing `frost-ed25519`, with `AnyGroup` dispatch. The other two suites follow when a network needs them.
- Envelope format, roster, DKG with echo broadcast, signing with independent verification.
- Desktop client, Noise over libp2p, and the extension host with **Bitcoin** as the first extension.

**Phase 2: mobile**
- Android and iOS clients via UniFFI. StrongBox / Secure Enclave DIKs. Foreground protocol runs.
- Mailbox + push relay. Invite deep links and QR codes.
- Device rotation and share repair.

**Phase 3: networks and backups**
- Extension approval flow and per-network keys. **Cashu** as the second extension, as the example of a Bitcoin-backed asset, including shared state (section 9.6).
- Agreed rates and backing reports (section 9.5), with a sample extension and a guide for communities that want to make their own asset.
- Tier 1 and Tier 3 backups via `backup-provider`.
- Migration wizard.

**Phase 4: hardware and scale**
- ESP32 member firmware: Wi-Fi, QR verification by camera and screen, DKG, signing and a built-in Bitcoin reader.
- Hybrid post-quantum encryption for DKG messages, and a post-quantum ciphersuite once Bitcoin has chosen a signature.
- Share refresh. ROAST-style coordination for large groups. MLS for async messaging.

---

## 18. Open questions

1. **Multiple devices per member.** Should Alice be able to sign from her phone *or* her laptop? Options: give each device its own FROST share (which changes `n` and makes the threshold mean "devices" not "people"), or use a nested 1-of-2 inside Alice's slot (complex). v1 says one device per member per group.
2. **Username uniqueness across groups.** Usernames are per group today. Do we want a global namespace? It would need a registry, which is a server or a blockchain, and that's a lot to take on.
3. **Extension distribution.** For desktop and Android outside the store: a signed index on a website? Content-addressed via IPFS? Peer-to-peer within the group (one member uploads, others fetch from them by hash)? The last fits the philosophy best.
4. **Proposal privacy.** Do all `n` members see every proposal, or only those asked to sign? Default: all members see everything. That's the point of a shared treasury.
5. **Legal and regulatory.** Depending on jurisdiction, software that coordinates group custody may draw regulatory attention, especially the server variant if we operate it. This needs a lawyer before any hosted offering.
6. **Nonces and slow signing.** Section 7.4 keeps signing nonces in memory only, so an approval is lost if the app closes before enough members answer. Saving them would let people approve hours apart, but a nonce must never be used twice. If we save them, each one has to be encrypted, tied to one transaction, and deleted before its signature share is sent.
7. **Who reviews extensions?** Curated extensions carry the project's signature, so someone has to check each one and each update. We need to decide who, how, and what happens when a bad one gets through.
8. **Signing that takes several steps.** The interface assumes one round of `sign-request`s per payment. Some networks need the group to sign, wait for an answer, and sign again. Do we add sessions to the interface, or leave those networks out?
9. **Changing an agreed rate.** Lowering it takes value from everyone who holds the asset. Should it need more approvals than a payment, or a waiting period?
