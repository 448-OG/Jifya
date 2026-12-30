# Jifya design notes

This is the long version, for people who want the details. Start with the [README](../README.md) if you're new here.

Most of what follows is a plan, not a description of finished code. The README says what works today. Names such as `treasury-core` are working titles.

---

## 1. Introduction

Most groups that hold money together still trust one person with the keys. Think of a club treasurer, a small DAO, a family that shares savings, or a co-op paying its suppliers. That treasurer holds the bank login or the seed phrase, and everyone else hopes they stay honest, stay healthy and don't lose their phone. Crypto multisig wallets were supposed to fix this. In practice they ask every member to buy a hardware wallet, keep a recovery phrase somewhere safe, and learn a new tool for each blockchain. Most people never get past that point.

This project takes a different route. It uses **FROST**, a threshold signature scheme. A group of people jointly creates a single public key, and no one, at any point, holds the matching private key. Each member keeps only a *share*. To move money, some agreed number of members (say 3 of 5) each produce a partial signature with their share. The partial signatures combine into one ordinary-looking signature. To the blockchain or payment network it looks as if a single key signed. Inside the group, no single phone, person or server could have done it alone.

The bet behind this design is simple: **the phone people already carry is good enough to be one of those members.** Modern phones have secure hardware, get regular updates and are always with their owner. Add a peer-to-peer app that handles the hard parts automatically (key generation, signing rounds, recovery when someone loses a phone), and a shared treasury becomes something a group of friends can set up in five minutes by scanning each other's QR codes.

Three ideas run through the rest of this document:

1. **Two kinds of keys, kept separate.** Every *device* has an identity key that never leaves the device, and that is encrypted by its secure hardware. It answers the question "is this message really from Alice's phone?". Every *member* has a FROST share. The shares answer "has the group agreed to spend this money?". Stealing one kind of key does not give you the other.
2. **Network-agnostic through sandboxed plugins.** The core knows nothing about any particular decentralized finance network or bank. Each network is supported by a WebAssembly plugin (`wasm32-wasip2`). The plugin parses transactions, tells the app what to show the user, and computes exactly what must be signed. The group has to approve a plugin before it can run.
3. **No seed phrases.** If a member loses their device, a threshold of the other members can help them rebuild their share on a new device. Nobody ever writes down 24 words.

The rest of the document covers how each part works, where the sharp edges are, and what we are deliberately leaving out of the first version.

---

## 2. Goals and non-goals

### Goals

- A FROST treasury library that is generic over `frost-ed25519`, `frost-secp256k1-tr` (x-only Schnorr with key tweaking), `frost-secp256k1` (plain secp256k1 Schnorr) and `frost-p256`, built on `frost-core`.
- Mobile-first clients (Android, iOS) and desktop clients (Linux, macOS, Windows), all with equal rights in the network.
- Fully peer-to-peer operation, with an optional, *untrusted* server variant for groups that want better delivery and availability.
- Transaction parsing, display and sighash computation through group-approved `wasm32-wasip2` components.
- Recovery without seed phrases, using the repairable threshold scheme.
- Clear security tiers, so a book club and a company with a seven-figure reserve can use the same software with different settings.
- ESP32 devices that join a group as full members, with their own share, network connection, screen and camera.
- A path to external signers (USB devices) behind a single signer abstraction.

### Non-goals (for v1)

- Custody of fiat accounts at banks that offer no API for signed instructions.
- Anonymity at the network level. Members know each other. We protect message contents and limit metadata, but we are not trying to be Tor.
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
| **Envelope** | The signed wrapper around every protocol message: DKG packages, commitments, signature shares, roster updates, plugin approvals. |
| **Roster** | The signed list mapping usernames → FROST identifiers → current device keys for a group. |
| **Share / KeyPackage** | The member's secret signing share, plus public data. This is the only truly secret FROST material. |
| **PublicKeyPackage** | The group verifying key and every member's verifying share. Public. |
| **Plugin** | A `wasm32-wasip2` component that implements one of the WIT worlds in section 9. |
| **Coordinator** | Whichever member runs a signing session. A role, not a privileged node. |

---

## 4. System overview

```
┌───────────────────────────────────────────────────────────────────┐
│                         Client (any device)                       │
│                                                                   │
│  ┌──────────────┐   ┌─────────────────┐   ┌────────────────────┐  │
│  │  UI (native  │◄──┤  Treasury core  ├──►│ Plugin host        │  │
│  │  or Tauri)   │   │  (Rust)         │   │ (wasmtime, WASI p2)│  │
│  └──────────────┘   │                 │   │  • tx-parser       │  │
│                     │  • group state  │   │  • chain-connector │  │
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
treasury-plugins/       # wasmtime host, WIT bindings, approval checks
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

- **Key tweaking.** Some decentralized finance networks require the group key to be tweaked (for example with a commitment to alternative spending scripts), and that tweak has to be applied consistently at signing time. `frost-secp256k1-tr` handles this, but our signing API must carry an optional tweak input (such as a script merkle root) through to it.
- **Verifying-key encoding expected by the network** (x-only 32 bytes for the `-tr` suite, compressed SEC1 for other secp256k1 and P-256 uses, 32-byte Edwards point for Ed25519).
- **Address derivation.** This belongs to the network plugin, not to the core. The core only exports the encoded key.

### 5.2 Which ciphersuite reaches which network

This table is the honest version of "manage anything":

| Ciphersuite | Signature produced | Works natively with | Doesn't work natively with |
|---|---|---|---|
| `frost-ed25519` | Standard Ed25519 (RFC 8032 compatible) | Decentralized finance networks whose accounts verify plain Ed25519 | Networks that expect hierarchical (HD) key derivation from one master key (FROST keys are not HD-derived) |
| `frost-secp256k1-tr` | x-only Schnorr over secp256k1, with key tweaking | Decentralized finance networks whose scripts verify this x-only Schnorr variant | Account or output types that accept only ECDSA |
| `frost-secp256k1` | Schnorr over secp256k1 with the RFC 9591 hash, **not** the x-only variant | Smart-contract accounts that verify it; custom protocols | Networks that need the x-only variant (use `-tr`); ECDSA-only accounts |
| `frost-p256` | Schnorr over P-256 | Custom verifiers, some enterprise PKI uses | Anything that expects ECDSA P-256 (WebAuthn, passkeys, most HSM-backed systems) |

Takeaways:

- For networks that verify the x-only Schnorr variant, the ciphersuite is `frost-secp256k1-tr`, not `frost-secp256k1`. The two produce different signatures. We support both, but a network plugin must refuse a group with the wrong suite.
- For decentralized finance networks whose ordinary accounts verify only ECDSA, the route is a **smart-contract account**. The contract verifies the Schnorr signature, either with a known trick that reuses the network's built-in signature-recovery function to check a secp256k1 Schnorr signature cheaply, or through an account-abstraction validator. That is a plugin plus a one-time contract deployment, not a core change.
- `frost-p256` is mostly useful for non-blockchain systems where we control the verifier: signed payment instructions to a custodian, internal approvals, or enterprise integrations.

A group is created for one ciphersuite. A treasury that holds assets on two networks with different signature schemes is two groups with the same roster. The UI shows them as one treasury.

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
2. In the **signing session transcript**. Every round-1 and round-2 envelope signs over `(group_id, session_id, username, identifier, sighash, plugin_hash, proposal_hash)`, so a member's approval is recorded against a specific username and transaction.
3. In the **roster**, which every member signs at the end of DKG and which maps username → identifier → device key.

Result: an attacker with a stolen device key can send envelopes that look like they came from Alice. But without Alice's signing share they cannot produce a valid share, and without `t` shares they cannot produce a group signature. The device key gives you a voice in the conversation, not a vote.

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
    pub kind: EnvelopeKind,         // Dkg1, Dkg2, Commit, SigShare, Proposal, Roster, PluginApproval, Repair...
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

The initiator chooses a ciphersuite (usually picked for them by the network plugin), `t`, `n`, the policy tier (section 12) and the initial plugin set. They then invite members.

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
5. Every member signs the final **roster** (usernames, identifiers, DIKs, the `PublicKeyPackage` hash, policy, approved plugin hashes). The group becomes ACTIVE only when all `n` roster signatures are present.

There is no automatic timeout. The app shows who the group is waiting for, and members can cancel. A cancelled setup, or one that fails a check, starts again from part 1 with fresh randomness. Its old state is deleted and never reused.

### 7.4 Signing

```
Proposal ──► each member independently parses & computes sighash via plugin
         ──► member approves (biometric) ──► round 1 commitment
         ──► coordinator builds SigningPackage once t commitments are in
         ──► round 2 signature shares ──► aggregate ──► verify ──► broadcast via connector
```

The key steps in more detail:

1. **Proposal.** Any member creates a proposal: the raw unsigned transaction (or a partially signed transaction format), the network plugin id and hash, plus any context the parser needs. On some networks, for example, the signing hash commits to the amount and locking script of every input being spent, so that previous-output data must be included.
2. **Independent verification.** *Every* approving device runs the approved parser plugin on the raw transaction itself. It renders the UI from the parser's output and computes the sighash locally. A device never trusts a sighash computed by the proposer or coordinator. This is the most important rule in the signing design: **what you see is computed from the same bytes as what you sign, on your own device.**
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

## 9. Plugins (`wasm32-wasip2`)

### 9.1 Why components

`wasm32-wasip2` and the component model give us typed interfaces (WIT), capability-based sandboxing and one binary that runs on every desktop and mobile host. A plugin gets only the imports the host chooses to link, which is exactly the property we want for code that sits between a user and their money.

Host runtime: **wasmtime**, with fuel metering and memory limits per call. On iOS, JIT is not allowed for App Store apps, so we run wasmtime's Pulley interpreter, or precompile components ahead of time when we ship them. Either way, plan for interpreted performance on iOS: parsers are small, so this is fine.

### 9.2 Plugin worlds

There are three worlds, with deliberately different capabilities:

```wit
package treasury:plugin@0.1.0;

interface types {
  record asset { chain: string, id: string, symbol: string, decimals: u8 }
  record amount { asset: asset, value: string }      // decimal string, no floats
  variant ui-element {
    heading(string),
    field(tuple<string, string>),                    // label, value
    amount(amount),
    address(tuple<string, string>),                  // label, encoded address
    warning(string),
    danger(string),                                  // red, requires extra confirmation
    raw-hex(tuple<string, list<u8>>),                // collapsible
    group(tuple<string, list<ui-element>>),
  }
  record parsed-tx {
    summary: list<ui-element>,
    details: list<ui-element>,
    sighashes: list<list<u8>>,                       // what FROST must sign, one per input if needed
    risk-flags: list<string>,
  }
}

/// Pure: no network, no clock, no filesystem, no randomness.
world tx-parser {
  use types.{parsed-tx};
  export parse: func(raw: list<u8>, context: list<u8>, group-key: list<u8>) -> result<parsed-tx, string>;
  export finalize: func(raw: list<u8>, signatures: list<list<u8>>) -> result<list<u8>, string>;
  export derive-address: func(group-key: list<u8>, params: list<u8>) -> result<string, string>;
}

/// Talks to the outside world. Never sees shares or the approval flow.
world chain-connector {
  import wasi:http/outgoing-handler@0.2.0;
  export balances: func(address: string) -> result<list<types.amount>, string>;
  export fetch-context: func(raw: list<u8>) -> result<list<u8>, string>;   // e.g. previous outputs being spent
  export broadcast: func(signed: list<u8>) -> result<string, string>;
}

/// Stores and fetches opaque, already-encrypted blobs.
world backup-provider {
  import wasi:http/outgoing-handler@0.2.0;
  export put: func(key: string, blob: list<u8>) -> result<_, string>;
  export get: func(key: string) -> result<list<u8>, string>;
}
```

Design notes:

- **The parser is pure and deterministic.** It runs on every approver's device, and all of them must agree on the sighash. No WASI imports are linked except perhaps `wasi:random` stubbed to fail. If two devices compute different sighashes from the same bytes, signing aborts loudly.
- **Parser and connector are separate on purpose.** The connector can lie about balances or fee rates, but it can't change what you see or what you sign. The worst it can do is refuse to broadcast or feed the parser bad context. On networks whose signing hash commits to the inputs being spent, bad context makes the signature invalid, so the transaction fails rather than doing something you didn't approve.
- **The UI is declarative data, not HTML.** Plugins return a small set of `ui-element`s that each client renders natively. That keeps plugins from drawing fake "Approve" buttons or hiding text with CSS. `danger` elements force a second confirmation.
- **Backup providers only ever see ciphertext.** The host encrypts before calling `put` (section 10).

### 9.3 Gating and approval

A plugin is identified by `blake3(component_bytes)`. A group's roster lists approved plugin hashes per world. A plugin runs inside a group only if its hash is in that list.

- **Curated plugins** are signed by the project's release key. The roster can approve them with the normal policy (for example `t` member signatures).
- **Community or custom plugins** need **all `n` members** to sign a `PluginApproval` envelope naming the exact hash, as you specified. The client shows the source URL, the reproducible-build attestation if one exists, and a clear "this is unaudited code" warning.
- Updating a plugin means a new hash, so a new approval. Groups can pin versions forever.
- Optionally, approval can be signed by the **group key itself** (a FROST signature over the plugin hash). That gives a single compact proof which a server variant or a hardware signer can check without knowing the roster.

### 9.4 What about small devices?

An ESP32 can't run wasmtime comfortably, and it shouldn't have to. An ESP32 member has a parser built into its firmware for the networks it supports, starting with Bitcoin. It reads the raw transaction, works out the sighash and shows the result on its own screen, just as a phone does. It never signs a hash that another member worked out.

For devices that can only sign, the phone or desktop runs the parser and sends a **compact summary** alongside the sighash: destination, amount, fee. This is weaker, because the device has to trust the summary. Ledger and Trezor parse on the device for the same reason.

---

## 10. Storage, backup and recovery

### 10.1 What is secret and what isn't

This is the area most likely to be misunderstood, so here it is spelled out:

| Item | Secret? | Notes |
|---|---|---|
| `PublicKeyPackage` (group key + all verifying shares) | No | Back up anywhere. Losing it is an inconvenience: any member can resend it. |
| Roster, policy, plugin approvals | No (but integrity matters) | Signed. Back up anywhere. |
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

**Tier 3: custom backup provider (critical ops).** Through a `backup-provider` plugin: a company S3 bucket, a self-hosted server, an HSM, a safe-deposit USB key. The share is encrypted under a key derived from a separate backup secret, for example a hardware key or a passphrase held by the organization's security team. The plugin never sees plaintext.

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
| Plugins | Curated | Curated | Curated, pinned versions |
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
- **Network watcher**: runs connector plugins, alerts on incoming funds and confirmations.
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
| A malicious parser plugin | Possibly | Show one tx, sign another | All-`n` approval for custom plugins; hash pinning; independent parsing; sighash cross-check between devices |
| A malicious connector plugin | No | Lie about balances, censor broadcast | Separated from parser; multiple connectors |
| A malicious coordinator / server | No | Delay, drop, leak metadata | Signers verify `SigningPackage` locally; any member can coordinate |
| Social engineering of device rotation | Possibly, over time | Get a fake "Bob" approved, then repaired | Out-of-band verification, cooldown + veto, `n-1` approvals in Critical |
| Network attacker | No | Observe traffic timing | Noise encryption; relays see only ciphertext |
| Nonce reuse bug | **Yes** (that member's share) | Extract a share from two signatures | Nonces in memory only, session-bound, never persisted; fuzz the state machine |

---

## 17. Roadmap

**Phase 1: core**
- Generic `treasury-frost` over all four ciphersuites, with `AnyGroup` dispatch.
- Envelope format, roster, DKG with echo broadcast, signing with independent verification.
- Desktop client, Noise over libp2p, a single built-in parser for one decentralized finance network (using `frost-secp256k1-tr`), compiled as a component to prove the plugin interface.

**Phase 2: mobile**
- Android and iOS clients via UniFFI. StrongBox / Secure Enclave DIKs. Foreground protocol runs.
- Mailbox + push relay. Invite deep links and QR codes.
- Device rotation and share repair.

**Phase 3: networks and backups**
- Plugin approval flow. Parsers for Ed25519-based decentralized finance networks. Smart-contract account plugin (secp256k1 Schnorr verifier contract) for ECDSA-only networks.
- Tier 1 and Tier 3 backups via `backup-provider`.
- Migration wizard.

**Phase 4: hardware and scale**
- ESP32 member firmware: Wi-Fi, QR verification by camera and screen, DKG, signing and a built-in Bitcoin parser.
- Share refresh. ROAST-style coordination for large groups. MLS for async messaging.

---

## 18. Open questions

1. **Multiple devices per member.** Should Alice be able to sign from her phone *or* her laptop? Options: give each device its own FROST share (which changes `n` and makes the threshold mean "devices" not "people"), or use a nested 1-of-2 inside Alice's slot (complex). v1 says one device per member per group.
2. **Username uniqueness across groups.** Usernames are per group today. Do we want a global namespace? It would need a registry, which is a server or a blockchain, and that's a lot to take on.
3. **Plugin distribution.** A signed index on a website? Content-addressed via IPFS? Peer-to-peer within the group (one member uploads, others fetch from them by hash)? The last fits the philosophy best.
4. **Proposal privacy.** Do all `n` members see every proposal, or only those asked to sign? Default: all members see everything. That's the point of a shared treasury.
5. **Legal and regulatory.** Depending on jurisdiction, software that coordinates group custody may draw regulatory attention, especially the server variant if we operate it. This needs a lawyer before any hosted offering.
6. **Nonces and slow signing.** Section 7.4 keeps signing nonces in memory only, so an approval is lost if the app closes before enough members answer. Saving them would let people approve hours apart, but a nonce must never be used twice. If we save them, each one has to be encrypted, tied to one transaction, and deleted before its signature share is sent.
