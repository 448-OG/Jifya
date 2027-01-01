<p>
  <img align="left" src="jifya-logo.svg" alt="Animated kanga cloth. A pot tips over on one hearthstone, then sits level on three. The proverb reads: Jifya moja haliinjiki chungu." width="10%">
</p>


# Jifya

> **Jifya moja haliinjiki chungu:** one hearthstone can't hold up a pot. In the same way, one person can't move the group's money. It takes enough of you.

Jifya helps a group of people look after Bitcoin-backed assets together, using the phones they already own.

Bitcoin is the base. On top of it, each community chooses what to hold: Bitcoin itself, an asset that Bitcoin stands behind, or one the community makes for itself. Whatever you choose, the app shows what it's worth in Bitcoin.

If your savings group, co-op or family keeps money together, someone usually ends up holding the key. Everyone else has to hope that person stays honest, stays safe and never loses their phone. With Jifya, nobody holds the key. Each phone holds one *share* of it, and a payment only goes out when enough members say yes, for example any 3 out of 5.

There are no recovery words to write down and no special device to buy. It works like a group chat.

> [!WARNING]
> Jifya is an early prototype and nobody has audited it. **Please don't put real money in it.** The app screens on this page are designs, not screenshots. [Where things stand](#where-things-stand) says what works today.

**On this page:** 

- [Try it yourself](#try-it-yourself)
- [How it works](#how-it-works) 
-  [What it looks like](#what-it-looks-like) 
- [Knowing who is who](#knowing-who-is-who) 
- [Bitcoin-backed assets](#bitcoin-backed-assets) 
- [Architecture](#architecture) 
- [ESP32 members](#esp32-members) 
- [What it can't protect you from](#what-it-cant-protect-you-from) 
- [Where things stand](#where-things-stand)

---

## Try it yourself

You can watch a Jifya group make a Bitcoin payment on your own computer. Five members make a key together, two of them try to spend and can't, then three approve and the payment goes through.

It runs on *regtest*, a private Bitcoin network that only exists on your machine. The coins are pretend, there's no blockchain to download, and nothing can go wrong with real money.

**You'll need** a recent version of [Rust](https://rustup.rs), a C compiler, and [Bitcoin Core](https://bitcoincore.org/en/download/).

**1. Get the code**

```
git clone https://github.com/448-OG/Jifya
```

**2. Start your own Bitcoin network**

Make a folder for it:

```
mkdir ~/btc-dev
```

Save this one line in that folder, in a file called `bitcoin.conf`:

```ini
regtest=1
```

Then start it:

```
cd ~/btc-dev
bitcoind -datadir=. -daemonwait
```

**3. Let the group pay someone**

Go back to the `Jifya` folder you cloned, and run:

```
cargo run -p regtest
```

The first time takes a few minutes, because everything has to be built. Then you should see something like this:

```text
Five members set up a key with Jifya. Any 3 can approve.
Treasury: bcrt1ptkev5zg3h0td...

Two members approve:
  amina approved
  baraka approved
Not sent: 2 approved, but 3 are needed

Three members approve:
  baraka approved
  neema approved
  zawadi approved

Bitcoin accepted it: 8c94dc4e2b980c8a...
The shop has 0.10000000 BTC
```

That last part is a real Bitcoin node checking the group's signature and accepting it. As far as it can tell, one person signed.

All five members run inside one program here, so it shows that the key and the approvals work, not that the app is finished. If you'd like to read along, start with [`main.rs`](tests/regtest/src/main.rs), then [`group.rs`](tests/regtest/src/group.rs).

**When you're done,** stop the network:

```
cd ~/btc-dev
bitcoin-cli -datadir=. stop
```

<details>
<summary><b>If something goes wrong</b></summary>

- **"bitcoind isn't running":** start it again with step 2. If your network lives in another folder, put its full path in an environment variable called `BTC_DEV_DIR`.
- **"the coin is too small":** mining rewards shrink quickly on regtest, so this happens after a dozen or so runs. Stop the network, delete the `regtest` folder inside `btc-dev`, and start it again.
- **You don't want to install Bitcoin Core:** run `cargo test -p regtest` instead. It checks the group's signature the way Bitcoin would, without a node.

</details>

---

## How it works

### Making the key

<img src="docs/flow-key-setup.svg" alt="Animation: five phones create a shared key through a relay. Juma's phone is off for a night, the relay keeps his messages, and he catches up in the morning. Each phone ends up with one share." width="100%">

The phones make the key together. Cryptographers call this *distributed key generation*, or DKG. In the app it's just a button that says **Start key setup**.

Everyone has to take part, but not at the same moment. If Juma's battery dies, his messages wait for him and the rest of the group gets on with their day. A setup can take ten minutes or three days, and there's no countdown. The app shows who you're waiting for, and the group can stop and start again whenever it likes.

When it's done, there is one group key and every phone has a share of it. The whole key was never on any phone, not even for a second.

### Making a payment

<img src="docs/flow-payment.svg" alt="Animation: a request to pay for roof repairs goes to five members. Amina, Zawadi and Neema approve, their three pieces join into one signature, and the payment goes to Bitcoin." width="100%">

Someone asks for a payment in the chat. Each member's phone reads the transaction for itself and shows what it really does. Once enough people approve, their pieces join into a single signature.

On the Bitcoin blockchain, that looks like any ordinary payment from one key. Nobody watching can tell there's a group behind it, how many of you there are, or who approved. They can still see the amounts and addresses, as with any Bitcoin payment. [Bitcoin-backed assets](#bitcoin-backed-assets) can work a little differently.

---

## What it looks like

### Setting up the group key

<img src="docs/screens-key-setup.svg" alt="Three phone screens: a group chat with a Start key setup button, setup running while Juma is away, and the finished key with six words to compare." width="100%">

You tap once. After that the phones do the work, with no more prompts to approve.

The status card is the same everywhere in the app. Every member is a stone, and their stone lights up when their part is done. The small text shows which state in the code each card stands for.

<img src="docs/component-key-status.svg" alt="Six versions of the key setup status card: waiting for people, round 1, waiting for Juma, round 2, group key ready, and setup stopped." width="100%">

### Paying for something

<img src="docs/screens-payment.svg" alt="Three phone screens: a payment request in the chat, the review screen with a fingerprint, and the chat after three approvals." width="100%">

### Notifications

<img src="docs/screens-notifications.svg" alt="Android notification shade with an ongoing key setup notification, an iPhone lock screen with a Live Activity, and an iPhone with the Dynamic Island open." width="100%">

Android and iPhone have different rules for apps that work in the background, so Jifya does this differently on each.

| | Android | iPhone |
|---|---|---|
| **What you see** | An ongoing notification, with the pot in your status bar | A Live Activity on the lock screen and in the Dynamic Island |
| **What runs behind it** | A foreground service, only while your phone has work to do | A continued processing task on iOS 26 and later. On older versions, the app picks up when you open it |
| **The catch** | From Android 15, this type of service gets [6 hours in every 24](https://developer.android.com/develop/background-work/services/fgs/timeout) | The system [can stop the task](https://developer.apple.com/documentation/backgroundtasks/performing-long-running-tasks-on-ios-and-ipados), and a Live Activity doesn't keep an app running |
| **How we deal with it** | Do one step, save it, stop, and wake up when a message arrives | The same |

Saving after every step is what lets a setup last for days. It also means a phone that restarts halfway carries on where it left off.

The icons are ready to use: [`icon-app.svg`](docs/icon-app.svg), and the one-colour [`icon-notification.svg`](docs/icon-notification.svg) (white) and [`icon-notification-dark.svg`](docs/icon-notification-dark.svg).

---

## Knowing who is who

<img src="docs/screens-verify.svg" alt="Three phone screens: Amina shows her QR code, Baraka scans it, and his phone shows a safety number with Amina's username linked to her device key and FROST identifier." width="100%">

To the computer, Amina is a long string of letters and numbers. Nobody should have to recognise a friend that way, so Jifya uses usernames and does the matching for you.

Behind every username there are three things:

| What | What it's for | Who can see it |
|---|---|---|
| **FROST identifier** | Amina's place in the group. It's worked out from her username, so every phone gets the same answer | Everyone in the group |
| **Device key** (Ed25519) | Proves a message came from Amina's phone. A new phone has a new key | The public half: everyone in the group. The private half: only her phone |
| **Key share** | Her part of the group key. It's what approves a payment | Only her phone. It's never shown, sent or put in a QR code |

When you meet, you scan each other's codes, much like checking a safety number in Signal. The code holds a username and public keys, and nothing secret. If both phones show the same number, you know that `@amina` really is Amina's phone, and that nobody has slipped in between you. [ESP32 members](#esp32-members) do this too, with their own camera and screen.

### When someone gets a new phone

<img src="docs/screens-new-phone.svg" alt="Three phone screens: a warning that Juma's phone key changed, his old and new keys side by side, and the group approving his new phone." width="100%">

A new phone means a new device key, and everyone in the group sees that it changed. Usually it's just a new phone. Sometimes it's someone pretending to be Juma, so the group checks with him first.

Once enough members have approved, there's a waiting period in which anyone can still object. Then their phones help Juma's new one rebuild his share. None of them learns what it is.

---

## Bitcoin-backed assets

A Bitcoin-backed asset is something you can hold and spend because real Bitcoin stands behind it. Whoever issues it keeps the Bitcoin, and promises to swap the asset back at a set rate.

People use them because plain Bitcoin isn't always the best fit. It can be slow or expensive for small daily payments, and everyone can see the amounts. An asset on top can be quicker, cheaper or more private, while its value still comes from Bitcoin.

**Jifya doesn't choose for you.** Your community decides what its treasury holds.

<img src="docs/flow-extensions.svg" alt="Animation: Bitcoin, Cashu ecash and Soko tokens, an asset this community made for itself, take turns filling in the same payment review screen. Each one shows what it's worth in Bitcoin and who holds that Bitcoin." width="100%">

### An example: Cashu

[Cashu](https://cashu.space) is ecash backed by Bitcoin. You give Bitcoin to a *mint*, and the mint gives you ecash that you can spend privately and instantly. When you want your Bitcoin back, you hand the ecash in.

The sums are easy, because Cashu ecash can be counted in sats, the smallest unit of Bitcoin:

| Cashu ecash | Worth in Bitcoin |
|---|---|
| 1 sat | 1 sat |
| 45,000 sats | 0.00045 BTC |
| 100,000,000 sats | 1 BTC |

A Jifya group can hold ecash that's [locked to its group key](https://cashubtc.github.io/nuts/11), at mints that support it. It then takes enough members to spend it, just like Bitcoin.

Cashu is only an example here. Any Bitcoin-backed asset can work the same way, if its network accepts a group's signature.

### Making your own

A community can also run a small network of its own, with its own asset. Say the traders at a market want a token for paying each other. They call it **Soko**, and they agree on three things:

1. **What it's worth.** Members vote that 1 Soko is 100 sats. That makes 1,000,000 Soko worth 1 BTC.
2. **Who holds the Bitcoin.** Their Jifya treasury does. Before 1,200 Soko are handed out, 120,000 sats go into the reserve.
3. **Who can change the rules.** Enough members have to approve new Soko, a new rate or any payment out of the reserve, in the same way they approve everything else.

Jifya looks after the key, the approvals and the reserve. It doesn't create the network for you. Somebody still has to build and run that, and write the extension that connects it.

> [!IMPORTANT]
> **A rate is a promise, and it's only as good as the Bitcoin behind it.** If 1 Soko is meant to be 100 sats, but the reserve holds half of that, then it's really worth 50. The app shows the reserve next to the amount handed out whenever it can check both.
>
> It matters who holds that Bitcoin, too. If it's a mint or another company, they could lose it, freeze it or run away with it, however many of your members have to approve. Keep long-term savings in Bitcoin itself, held only by your group.

### How an asset gets into the app

<img src="docs/screens-extensions.svg" alt="Three phone screens: the assets a group can hold, the group approving Cashu after seeing what it's worth and who holds the Bitcoin, and a payment form filled in by its extension." width="100%">

No asset is built into Jifya's core, not even Bitcoin. The core does three things: it makes the key, collects approvals and signs. Everything about an asset and its network comes from an **extension**.

An extension is a small program that knows one network. It tells the app what to ask when you make a payment, reads the payment back so everyone can check it, says what it's worth in Bitcoin, and works out exactly what has to be signed. The app draws the screens itself, so an extension can fill in the boxes but it can't make a fake Approve button.

This is what keeps Jifya manageable. When a network changes, only its extension changes. When a community makes something new, it can write an extension without touching the code that looks after the keys.

Extensions decide what your group sees and signs, so nobody can add one alone. The group approves it first, and approves it again whenever it changes. Each one runs in a sandbox, where it can't reach your key shares or your other assets.

No extension has been built yet. Bitcoin comes first, followed by Cashu to prove that the idea works for more than one asset.

### Kinds of signature

An asset can only be held by a group key if its network accepts the kind of signature the group makes. Most networks built on Bitcoin use the same kind as Bitcoin's Taproot.

| Kind | Used for | In the code today |
|---|---|---|
| **secp256k1**, the Taproot kind | Bitcoin, Cashu and most networks built on Bitcoin | Yes |
| **secp256k1**, general | Smart contracts that check it | Planned |
| **Ed25519** | Networks whose accounts use Ed25519, including one you build | Yes |
| **P-256** | Networks and systems that agree to check it | Planned |
| **Post-quantum** | Bitcoin, once it adopts one | Waiting for Bitcoin |

All of these are *Schnorr* signatures, except the post-quantum ones. Older Bitcoin addresses, Ethereum-style accounts and passkeys expect a different kind, called ECDSA, even though they use the same curves. A network that only accepts ECDSA can't be used directly.

A group does one key setup for each kind it needs. If all your assets use the Taproot kind, that's one setup, and Jifya works out a separate key for each network from it. An extension for one network can't get a signature that's valid on another.

### When quantum computers arrive

A large enough quantum computer could break today's signatures. Bitcoin hasn't chosen a replacement yet. [BIP 360](https://github.com/bitcoin/bips/blob/master/bip-0360.mediawiki) is a draft of the first step, and the new signatures would come after it.

Key shares can't be converted to a new kind of signature. When the time comes, your group will do a new key setup and move its money across. Jifya is being built with that in mind: every message says which kind of signature it's for, and one group can hold several keys at once. Splitting a post-quantum key between people is still new. One of the first practical methods [works for up to 6 people](https://eprint.iacr.org/2026/013), so large groups may have to wait longer.

---

## Architecture

### The big picture

```mermaid
flowchart LR
    subgraph group["The group: every member holds 1 share"]
        A["Amina's phone"]
        B["Baraka's phone"]
        J["Juma's phone"]
        E["@duka<br/>ESP32 at the shop"]
    end
    R["Relay<br/>stores and forwards<br/>holds no shares"]
    N["Bitcoin, or a<br/>network built on it"]

    A <--> R
    B <--> R
    J <--> R
    E <-- "Wi-Fi" --> R
    A <-. "same Wi-Fi or nearby" .-> B
    A -- "signed payment" --> N
```

Members talk to each other directly when they can, and through a relay when they can't. A member can be a phone or an ESP32, and both work the same way. The relay is like a post office: it keeps messages for people who are away. It can't open the locked ones and it can't spend anything. If it disappears, the money is still safe and the group can use another relay.

### Inside the app

```mermaid
flowchart TB
    UI["App screens<br/>Kotlin on Android, Swift on iPhone"]:::planned
    FFI["Bindings (UniFFI)"]:::planned
    subgraph core["Shared Rust core"]
        OPS["frost-dkg-ops<br/>runs key setup and signing"]
        TYPES["frost-dkg-types<br/>messages, identities, encryption"]
        STORE["frost-store-ops<br/>saves progress on the phone"]:::partial
    end
    NET["Network<br/>relay and direct connections"]:::planned
    HOST["Extension sandbox<br/>WebAssembly, wasm32-wasip2"]:::planned
    subgraph ext["Extensions, approved by the group"]
        BTC["Bitcoin"]:::planned
        CASHU["Cashu,<br/>for example"]:::planned
        OTHER["Your own asset"]:::planned
    end
    HW["Phone keystore<br/>locks the secrets"]:::planned

    UI --> FFI --> OPS
    OPS --> TYPES
    OPS --> STORE
    STORE --> HW
    OPS --> NET
    OPS -- "what should we sign?" --> HOST
    HOST -- "fills in the screens" --> UI
    HOST --> BTC
    HOST --> CASHU
    HOST --> OTHER

    classDef planned stroke-dasharray: 5 5
    classDef partial stroke-dasharray: 2 2
```

Solid boxes are in this repository. The dotted box, storage, is only partly built. Dashed boxes are planned. The core never touches the network or the disk itself. It asks for those through two Rust traits, `FrostAuthenticatedChannel` and `FrostDkgStorage`, so the same code can run on a phone, on a laptop or inside a test.

### Inside an extension

```mermaid
flowchart LR
    subgraph sandbox["One extension, in its sandbox"]
        READ["Reader<br/>no internet, no clock, no files"]
        CONN["Connector<br/>internet only"]
    end
    CORE["Jifya core"]
    UI["App screens"]
    WEB["The network's servers<br/>or your own node"]

    CORE -- "a payment to read" --> READ
    READ -- "lines to show" --> UI
    READ -- "exactly what to sign" --> CORE
    CORE -- "a finished payment" --> CONN
    CONN <--> WEB
    CONN -- "balances, fees" --> UI
```

Each extension has two halves that can't talk to each other directly. The **reader** decides what you see and what gets signed, and it has no way to reach the internet. The **connector** can reach the internet, but it can't change what you're signing.

Every approving phone runs the reader for itself. If two phones get different answers from the same payment, nothing is signed.

The full interface is in the [design notes](docs/design.md#9-extensions-wasm32-wasip2).

### Key setup, step by step

```mermaid
sequenceDiagram
    autonumber
    participant A as Amina
    participant R as Relay
    participant J as Juma

    Note over A,J: Everyone has scanned everyone else's code

    rect rgba(128,128,128,0.12)
    Note over A,J: Round 1: public packages
    A->>R: Round 1 package, signed by Amina's device key
    Note over J: Phone is off
    R-->>R: Keeps it for Juma
    J->>R: Back online. What did I miss?
    R->>J: Amina's package
    J->>R: Round 1 package, signed by Juma's device key
    R->>A: Juma's package
    end

    rect rgba(128,128,128,0.12)
    Note over A,J: Echo: did we all get the same thing?
    A->>R: Hash of every round 1 package
    J->>R: Hash of every round 1 package
    Note over A,J: Any difference stops the setup
    end

    rect rgba(128,128,128,0.12)
    Note over A,J: Round 2: one locked package per person
    A->>R: Locked so only Juma can open it
    J->>R: Locked so only Amina can open it
    R->>J: Amina's package for Juma
    R->>A: Juma's package for Amina
    end

    Note over A,J: Each phone works out its own share and the group key
```

Round 2 packages are secret, even from the rest of the group. If they were posted openly in the chat, anyone could put the pieces together and rebuild the whole key. That's why each one is encrypted to a single person with [HPKE](https://www.rfc-editor.org/rfc/rfc9180) before it leaves the phone.

*In the code today:* round 1, round 2, the HPKE encryption, and signing every package with the device key. *Still to do:* the echo step.

These are the states each phone moves through. It saves its state after each one, so it can stop anywhere and carry on later.

```mermaid
stateDiagram-v2
    [*] --> InitCredentials
    InitCredentials --> QueryMinMax: username chosen
    QueryMinMax --> Round1: group size and threshold known
    Round1 --> Round2: everyone's round 1 package is in
    Round2 --> Part3: everyone's locked package is in
    Part3 --> Finalized: share worked out
    Finalized --> [*]
```

### Approving a payment

```mermaid
sequenceDiagram
    autonumber
    participant B as Baraka asks
    participant M as Members who approve
    participant C as Any member's phone
    participant N as The network

    B->>M: Unsigned payment
    Note over M: Each phone reads it with that<br/>network's extension and shows<br/>the amount, address and fee
    M->>C: Approve, with a one-time commitment
    Note over C: Waits until enough members have approved
    C->>M: The list of commitments
    Note over M: Check that it's still the same payment
    M->>C: Signature share
    Note over C: Joins the shares and checks the signature
    C->>N: Payment with one ordinary signature
```

Two rules matter most here. Every phone works out what it's signing from the payment itself, never from what another phone claims. And a one-time commitment is used exactly once, because using it twice would give away that member's share.

### What each key does

```mermaid
flowchart LR
    U["@amina"] --> ID["FROST identifier<br/>worked out from the username"]
    ID --- S["Key share<br/>approves payments"]
    U --> D["Device key, Ed25519<br/>signs her messages"]
    U --> X["Encryption key, X25519<br/>opens packages sent to her"]
    K["Phone keystore"] -. "encrypts at rest" .-> S
    K -. "encrypts at rest" .-> D
    K -. "encrypts at rest" .-> X
```

The secrets are stored encrypted, and the key that unlocks them stays inside the phone's keystore. They're only decrypted in memory for as long as they're needed, then wiped. Stealing a device key lets someone send messages as Amina, but it doesn't let them approve a payment.

### How big can a group be?

The plan is a limit of **1,000 members**. The amount of data grows roughly with the square of the group size, so large groups get heavy quickly.

| Group | Each phone downloads during setup |
|---|---|
| 3 of 5 | about 3 KB |
| 667 of 1,000 | about 23 MB |

These numbers are worked out from real message sizes in a 3-of-5 test (about 405 bytes for round 1 and 335 bytes for each round 2 package). The largest group we've actually run has five simulated members.

Pick a threshold you can still reach if two people lose their phones. That means having at least two more members than you need: 3 of 5 rather than 2 of 3.

---

## ESP32 members

<img src="docs/flow-esp32.svg" alt="Animation: a small ESP32 device called @duka and Amina's phone scan each other's codes. The ESP32 then makes the group key with everyone over Wi-Fi, shows a payment on its own screen, and adds its own approval when someone presses OK." width="100%">

An ESP32 can be a member of the group in its own right. It has its own username, its own keys and its own share. It gets online by itself, and no phone has to sit next to it.

To everyone else, it's just another member. It scans your code with its camera and shows you its own. It takes part in key setup, waits for people who are away, and shows payments on its screen for someone to approve. You could keep one at the shop or the community office, or give one to a member who doesn't have a smartphone. A group could even be made up entirely of these.

> [!NOTE]
> This is a design. The firmware hasn't been written, and nothing here has been tried on a real board yet.

### What it shows

<img src="docs/screens-esp32.svg" alt="Six small square screens: its QR code, scanning a code with the camera, comparing a safety number, key setup progress, a payment to approve, and a warning that a member's key changed." width="100%">

### Phone or ESP32?

| | Phone | ESP32 |
|---|---|---|
| **Its place in the group** | One member, one share | One member, one share |
| **Checking people** | Phone camera and screen | Its own camera and screen |
| **Getting online** | Mobile data or Wi-Fi | Wi-Fi |
| **Approving** | Fingerprint, face or PIN | PIN and the OK button |
| **Keeping secrets** | Encrypted by the phone's keystore | Encrypted flash, unlocked by a key burned into the chip |
| **Chat** | Full chat | Requests and alerts only |
| **Assets** | Any extension the group approves | Only the ones built into its firmware, starting with Bitcoin |

### Inside the device

```mermaid
flowchart TB
    subgraph hw["ESP32-S3 device"]
        CAM["Camera<br/>reads QR codes"] --> ID["Who is who<br/>usernames and keys"]
        ID --> LCD["Screen<br/>QR, progress, payments"]
        BTN["Buttons<br/>back, up, down, OK"] --> CORE
        ID --> CORE["Jifya core in Rust<br/>key setup and signing"]
        TX["Reads the payment<br/>works out what to sign"] --> LCD
        TX --> CORE
        FLASH[("Encrypted flash<br/>key share, device key, progress")] <--> CORE
        FUSE["HMAC peripheral<br/>key burned into eFuse"] -. "unlocks" .-> FLASH
        RNG["Hardware random numbers"] --> CORE
        CORE <--> WIFI["Wi-Fi"]
        WIFI --> TX
    end
    WIFI <--> R["Relay and<br/>other members"]
```

### How it joins the group

```mermaid
sequenceDiagram
    autonumber
    participant A as Amina's phone
    participant D as @duka (ESP32)
    participant G as Rest of the group

    Note over D: Someone gives it a name and a PIN.<br/>It makes its own device key
    D->>A: Shows its QR code, Amina scans it
    A->>D: Amina shows hers, its camera scans it
    Note over A,D: Same safety number on both screens? Press OK
    Note over D,G: The other members do the same

    D->>G: Round 1 package, over Wi-Fi
    G->>D: Everyone else's round 1 packages
    D->>G: A locked package for each member
    G->>D: Locked packages that only @duka can open
    Note over D: Works out its own share.<br/>The share never leaves the device
```

### Approving a payment from the device

```mermaid
sequenceDiagram
    autonumber
    participant G as Rest of the group
    participant D as @duka (ESP32)
    participant U as Whoever is at the shop

    G->>D: Unsigned transaction
    D->>D: Reads it and works out what to sign
    D->>U: Shows the amount, address and fee
    alt They enter the PIN and press OK
        U->>D: Approve
        D->>G: One-time commitment
        G->>D: The list of commitments
        D->>D: Checks it's still the same transaction
        D->>G: Signature share
    else They press Reject, or nobody is there
        Note over D,G: The payment can still go out<br/>if enough other members approve
    end
```

### Parts

Espressif's [ESP32-S3-EYE](https://github.com/espressif/esp-bsp/tree/master/bsp/esp32_s3_eye) is a good board to start on. It already has a camera, a 240×240 screen, buttons, 8 MB of flash and 8 MB of extra memory, so there's nothing to solder. These are its pins, taken from Espressif's own board files:

| Part | Signal | GPIO |
|---|---|---|
| **Camera** (OV2640) | XCLK, PCLK | 15, 13 |
| | VSYNC, HSYNC | 6, 7 |
| | D0 to D7 | 11, 9, 8, 10, 12, 18, 17, 16 |
| | I²C data, clock | 4, 5 |
| **Screen** (SPI) | Clock, data | 21, 47 |
| | DC, CS | 43, 44 |
| | Backlight | 48 |
| **Buttons** | Four, sharing one analogue pin | 1 |
| | Boot button | 0 |
| **USB** | D−, D+ (power and first install) | 19, 20 |

### What the firmware has to get right

- **Ask for a PIN before approving.** Otherwise, anyone who picks the device up has its vote.
- **Work out what to sign from the payment itself.** If it trusted a summary from another member, its screen would mean nothing.
- **Turn on secure boot and flash encryption.** Without them, someone holding the device could read the share or swap the firmware.
- **Wait for real randomness.** The chip's random numbers are only [guaranteed to be truly random](https://docs.espressif.com/projects/esp-idf/en/v5.2.8/esp32s3/api-reference/system/random.html) when Wi-Fi or Bluetooth is on, or when the firmware switches on another source. It must not make any keys before that.
- **Leave the microphone off.** The ESP32-S3-EYE has one and Jifya doesn't need it. A board made for Jifya should leave it out.

Being online has a price. A device on Wi-Fi can be attacked over the network, which a device that's never connected can't. It isn't a certified secure chip either, so it won't stop a skilled attacker who has it on a workbench. As with a lost phone, that puts one share at risk, and the threshold protects the rest.

It's also too small to run extensions the way a phone does, so support for each asset has to be built into its firmware. If it gets a payment it can't read, it refuses to sign. Keep that in mind when you choose your threshold: a group that uses other assets needs enough phones to approve without it.

We also need to measure how big a group it can handle. The largest groups need more data than its memory can hold at once, so it will probably suit small groups first.

**Other devices:** support for the SoloKeys Solo 2 Hacker, Baochip and similar boards is still at the research stage.

---

## What it can't protect you from

- **Enough members working together.** If any 3 out of 5 can approve, then any 3 can take the money. Choose your group and your threshold with that in mind.
- **A phone or ESP32 that's been taken and unlocked.** It can't spend alone, but it can show who's in the group and how much you have.
- **An asset that isn't really backed.** If whoever holds the Bitcoin loses it, freezes it or never had enough, your approvals can't bring it back.
- **A bad extension.** An extension that lies about a payment could trick the group into signing it. That's why extensions are checked, pinned to an exact version, and approved by the group.
- **Spyware.** Secrets have to be decrypted briefly to be used, and spyware on a phone could catch them. That puts one share at risk, not the fund.
- **People noticing that you talk.** A relay can't read locked messages, but it can see that two phones are in touch, and when. Jifya doesn't hide that.
- **Losing too many phones.** If fewer members are left than your threshold, nobody can recover the money.

## Where things stand

**Working**

- Key setup and a threshold signature, using test data. A prototype ran both across two devices, and the Rust core does the same with up to five simulated members.
- Encrypting each round 2 package so that only its recipient can open it.
- Signing every key setup message with the sender's device key, so a relay can't change one without being noticed.
- Key setup when people are away: messages can arrive late, twice or out of order.
- A Bitcoin payment approved by 3 of 5 simulated members, accepted by a real Bitcoin node on a private test network. [Try it yourself](#try-it-yourself).

To run all the tests, use `cargo test --workspace`. They don't need a Bitcoin node.

**In progress**

- The Android app. It's a private prototype for now, and it will be published when it's ready for alpha testing.

**Next**

1. Bitcoin payments in the app, and a first group payment on a public test network. Today they only work in the test above, so **the app can't pay with Bitcoin yet**.
2. The extension sandbox, with Bitcoin as the first extension.
3. The echo step, QR verification, new phones and rebuilding a lost share.
4. An Android alpha, then iPhone.
5. A first Bitcoin-backed asset, with Cashu as the example. It uses the same kind of signature as Bitcoin, so it's a good test of whether the design works for more than one asset.
6. A guide and a sample extension for communities that want to make their own.
7. Fuzzing, Lean proofs for the most sensitive rules, and an outside security review.
8. ESP32 firmware, so a device can join a group as a member.

The project used to be called Auth-F, so you'll still see the old name in the repository for a while. The [design notes](docs/design.md) go into more depth on extensions, backups, policies and the threat model.

## Licence

[AGPL-3.0](LICENSE). You're free to use, study, change and share it. If you run a changed version as a service, you have to share your changes too.
