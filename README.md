<p>
  <img align="left" src="jifya-logo.svg" alt="Animated kanga cloth. A pot tips over on one hearthstone, then sits level on three. The proverb reads: Jifya moja haliinjiki chungu." width="10%">
</p>


# Jifya

> **Jifya moja haliinjiki chungu:** one hearthstone can't hold up a pot. In the same way, one person can't move the group's money. It takes enough of you.

Jifya helps a group of people look after Bitcoin together, using the phones they already own.

If your savings group, co-op or family keeps money together, someone usually ends up holding the key. Everyone else has to hope that person stays honest, stays safe and never loses their phone. With Jifya, nobody holds the key. Each phone holds one *share* of it, and a payment only goes out when enough members say yes, for example any 3 out of 5.

There are no recovery words to write down and no special device to buy. It works like a group chat.

> [!WARNING]
> Jifya is an early prototype and nobody has audited it. **Please don't put real money in it.** The app screens on this page are designs, not screenshots. [Where things stand](#where-things-stand) says what works today.

**On this page:** [How it works](#how-it-works) · [What it looks like](#what-it-looks-like) · [Knowing who is who](#knowing-who-is-who) · [Architecture](#architecture) · [ESP32 members](#esp32-members) · [What it can't protect you from](#what-it-cant-protect-you-from) · [Where things stand](#where-things-stand)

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

On the blockchain, that looks like any ordinary payment from one key. Nobody watching can tell there's a group behind it, how many of you there are, or who approved. They can still see the amounts and addresses, as with any Bitcoin payment.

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
    N["Bitcoin network"]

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
    BTC["Bitcoin<br/>reads and builds transactions"]:::planned
    HW["Phone keystore<br/>locks the secrets"]:::planned

    UI --> FFI --> OPS
    OPS --> TYPES
    OPS --> STORE
    STORE --> HW
    OPS --> NET
    OPS --> BTC

    classDef planned stroke-dasharray: 5 5
    classDef partial stroke-dasharray: 2 2
```

Solid boxes are in this repository. The dotted box, storage, is only partly built. Dashed boxes are planned. The core never touches the network or the disk itself. It asks for those through two Rust traits, `FrostAuthenticatedChannel` and `FrostDkgStorage`, so the same code can run on a phone, on a laptop or inside a test.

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
    participant N as Bitcoin

    B->>M: Unsigned transaction
    Note over M: Each phone reads it and shows<br/>the amount, address and fee
    M->>C: Approve, with a one-time commitment
    Note over C: Waits until enough members have approved
    C->>M: The list of commitments
    Note over M: Check that it's still the same transaction
    M->>C: Signature share
    Note over C: Joins the shares and checks the signature
    C->>N: One ordinary Taproot signature
```

Two rules matter most here. Every phone works out what it's signing from the transaction itself, never from what another phone claims. And a one-time commitment is used exactly once, because using it twice would give away that member's share.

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

We also need to measure how big a group it can handle. The largest groups need more data than its memory can hold at once, so it will probably suit small groups first.

**Other devices:** support for the SoloKeys Solo 2 Hacker, Baochip and similar boards is still at the research stage.

---

## What it can't protect you from

- **Enough members working together.** If any 3 out of 5 can approve, then any 3 can take the money. Choose your group and your threshold with that in mind.
- **A phone or ESP32 that's been taken and unlocked.** It can't spend alone, but it can show who's in the group and how much you have.
- **Spyware.** Secrets have to be decrypted briefly to be used, and spyware on a phone could catch them. That puts one share at risk, not the fund.
- **People noticing that you talk.** A relay can't read locked messages, but it can see that two phones are in touch, and when. Jifya doesn't hide that.
- **Losing too many phones.** If fewer members are left than your threshold, nobody can recover the money.

## Where things stand

**Working**

- Key setup and a threshold signature, using test data. A prototype ran both across two devices, and the Rust core does the same with up to five simulated members.
- Encrypting each round 2 package so that only its recipient can open it.
- Signing every key setup message with the sender's device key, so a relay can't change one without being noticed.
- Key setup when people are away: messages can arrive late, twice or out of order.

You can run all of this yourself with `cargo test --workspace`.

**In progress**

- The Android app. It's a private prototype for now, and it will be published when it's ready for alpha testing.

**Next**

1. Bitcoin support with Taproot (`frost-secp256k1-tr`). The code only supports Ed25519 today, so **it can't sign a Bitcoin transaction yet**.
2. The echo step, QR verification, new phones and rebuilding a lost share.
3. An Android alpha, then iPhone.
4. Fuzzing, Lean proofs for the most sensitive rules, and an outside security review.
5. ESP32 firmware, so a device can join a group as a member.

The project used to be called Auth-F, so you'll still see the old name in the repository for a while. The [design notes](docs/design.md) go into more depth on plugins, backups, policies and the threat model.

## Licence

[AGPL-3.0](LICENSE). You're free to use, study, change and share it. If you run a changed version as a service, you have to share your changes too.
