//! Talks to your local `bitcoind`. The node holds no keys. It only checks
//! payments and stores the chain.

use std::{env, fs, path::PathBuf};

use bitcoin::{
    Address, Amount, Block, OutPoint, Transaction, Txid,
    consensus::encode::{deserialize_hex, serialize_hex},
};
use jsonrpc::http::bitreq_http;
use serde_json::{Value, json, value::to_raw_value};

use crate::{Result, payment::Coin};

const URL: &str = "http://127.0.0.1:18443";

pub struct Node {
    client: jsonrpc::Client,
}

impl Node {
    /// Uses the node in `~/btc-dev`, or in the folder named by `BTC_DEV_DIR`.
    pub fn connect() -> Result<Self> {
        let folder = match env::var_os("BTC_DEV_DIR") {
            Some(folder) => PathBuf::from(folder),
            None => env::home_dir()
                .ok_or("can't find your home folder")?
                .join("btc-dev"),
        };

        // bitcoind writes a new password to this file each time it starts
        let password = fs::read_to_string(folder.join("regtest/.cookie"))
            .map_err(|_| format!("bitcoind isn't running in {}", folder.display()))?;
        let transport = bitreq_http::Builder::new()
            .url(URL)?
            .cookie_auth(password)
            .build();
        let node = Self {
            client: jsonrpc::Client::with_transport(transport),
        };

        // The group's key is thrown away at the end, so stay away from real money
        if node.ask("getblockchaininfo", json!([]))?["chain"] != "regtest" {
            return Err("this only runs on regtest".into());
        }

        Ok(node)
    }

    /// Sends one command, like typing it after `bitcoin-cli`.
    fn ask(&self, command: &str, arguments: Value) -> Result<Value> {
        let arguments = to_raw_value(&arguments)?;

        Ok(self.client.call(command, Some(&arguments))?)
    }

    pub fn block_count(&self) -> Result<Value> {
        self.ask("getblockcount", json!([]))
    }

    /// Mines a block that pays `address`, and 100 more so the reward can be spent.
    pub fn mine_a_coin(&self, address: &Address) -> Result<Coin> {
        let blocks = self.ask("generatetoaddress", json!([101, address]))?;
        let first = self.ask("getblock", json!([blocks[0], 0]))?;
        let first: Block = deserialize_hex(first.as_str().ok_or("expected a block")?)?;
        let reward = &first.txdata[0];

        Ok(Coin {
            id: OutPoint::new(reward.compute_txid(), 0),
            output: reward.output[0].clone(),
        })
    }

    /// Sends the payment and mines a block to confirm it.
    pub fn send(&self, payment: &Transaction, miner: &Address) -> Result<Txid> {
        let id = self.ask("sendrawtransaction", json!([serialize_hex(payment)]))?;
        self.ask("generatetoaddress", json!([1, miner]))?;

        Ok(serde_json::from_value(id)?)
    }

    pub fn balance(&self, address: &Address) -> Result<Amount> {
        let found = self.ask(
            "scantxoutset",
            json!(["start", [format!("addr({address})")]]),
        )?;
        let total = found["total_amount"].as_f64().ok_or("expected an amount")?;

        Ok(Amount::from_btc(total)?)
    }
}
