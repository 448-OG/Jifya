//! A Jifya group makes a payment on your local Bitcoin network.
//!
//!     cargo run -p regtest

mod group;
mod node;
mod payment;
mod wallet;

use group::Group;
use node::Node;
use payment::Payment;
use wallet::Wallet;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    smol::block_on(run())
}

async fn run() -> Result<()> {
    let node = Node::connect()?;
    println!("Connected to regtest. Blocks: {}", node.block_count()?);

    println!("\nFive members set up a key with Jifya. Any 3 can approve.");
    let group = Group::new(3, &["amina", "baraka", "neema", "juma", "zawadi"]).await?;
    println!("Treasury: {}", group.address());

    println!("\nThe treasury gets a coin.");
    let coin = node.mine_a_coin(group.address())?;
    println!("Worth: {}", coin.value());

    println!("\nSomeone asks to pay a shop.");
    let shop = Wallet::new();
    let payment = Payment::new(coin, shop.address(), 10_000_000, group.address())?;
    print!("{payment}");

    println!("\nTwo members approve:");
    match group.approve(&payment, &["amina", "baraka"]).await {
        Ok(_) => return Err("two approvals should never be enough".into()),
        Err(error) => println!("Not sent: {error}"),
    }

    println!("\nThree members approve:");
    let signature = group
        .approve(&payment, &["baraka", "neema", "zawadi"])
        .await?;
    println!("Group signature: {signature}");

    let id = node.send(&payment.sign_with(signature), group.address())?;
    println!("\nBitcoin accepted it: {id}");
    println!("The shop has {}", node.balance(shop.address())?);

    Ok(())
}
