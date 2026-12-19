//! SplitPay Stellar — automatic revenue splitting on Soroban.
//!
//! A creator (or warung, band, open-source team) configures 2–5 recipients
//! with basis-point shares that must sum to 10_000 (100%). Anyone can then
//! pay the contract through a payment link/QR; the contract immediately
//! forwards each share to its recipient in the same transaction. No
//! custodian, no manual bookkeeping, every split is verifiable on-chain.

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, symbol_short, token, Address, Env,
    Symbol, Vec,
};

const ADMIN: Symbol = symbol_short!("ADMIN");
const TOKEN: Symbol = symbol_short!("TOKEN");
const SPLIT: Symbol = symbol_short!("SPLIT");
const TOTAL: Symbol = symbol_short!("TOTAL");
const COUNT: Symbol = symbol_short!("COUNT");

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidSplit = 3,
    InvalidAmount = 4,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recipient {
    pub address: Address,
    /// Share in basis points (100 = 1%). All shares must sum to 10_000.
    pub bps: u32,
}

#[contract]
pub struct SplitPay;

#[contractimpl]
impl SplitPay {
    /// Set up the contract once: admin, the token contract to split
    /// (e.g. the native XLM Stellar Asset Contract on testnet), and the
    /// recipient shares.
    pub fn initialize(
        env: Env,
        admin: Address,
        token: Address,
        recipients: Vec<Recipient>,
    ) -> Result<(), Error> {
        if env.storage().instance().has(&ADMIN) {
            return Err(Error::AlreadyInitialized);
        }
        validate_split(&recipients)?;
        env.storage().instance().set(&ADMIN, &admin);
        env.storage().instance().set(&TOKEN, &token);
        env.storage().instance().set(&SPLIT, &recipients);
        env.storage().instance().set(&TOTAL, &0i128);
        env.storage().instance().set(&COUNT, &0u64);
        Ok(())
    }

    /// Pay `amount` of the configured token; it is split to all recipients
    /// atomically. Rounding remainder goes to the first recipient so no
    /// stroop is ever stranded in the contract.
    pub fn pay(env: Env, from: Address, amount: i128) -> Result<(), Error> {
        from.require_auth();
        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let token_addr: Address = env
            .storage()
            .instance()
            .get(&TOKEN)
            .ok_or(Error::NotInitialized)?;
        let recipients: Vec<Recipient> = env
            .storage()
            .instance()
            .get(&SPLIT)
            .ok_or(Error::NotInitialized)?;

        let client = token::Client::new(&env, &token_addr);
        let contract_addr = env.current_contract_address();
        client.transfer(&from, &contract_addr, &amount);

        let mut distributed: i128 = 0;
        for (i, r) in recipients.iter().enumerate() {
            let share = if i == 0 {
                // First recipient also absorbs the rounding remainder,
                // computed after the other shares below via a second pass
                // would cost extra transfers; instead compute directly:
                amount - recipients
                    .iter()
                    .skip(1)
                    .map(|x| amount * x.bps as i128 / 10_000)
                    .sum::<i128>()
            } else {
                amount * r.bps as i128 / 10_000
            };
            if share > 0 {
                client.transfer(&contract_addr, &r.address, &share);
                distributed += share;
            }
        }
        debug_assert_eq!(distributed, amount);

        let total: i128 = env.storage().instance().get(&TOTAL).unwrap_or(0);
        let count: u64 = env.storage().instance().get(&COUNT).unwrap_or(0);
        env.storage().instance().set(&TOTAL, &(total + amount));
        env.storage().instance().set(&COUNT, &(count + 1));

        env.events()
            .publish((symbol_short!("pay"), from), amount);
        Ok(())
    }

    /// Admin-only: replace the recipient split (e.g. a new editor joins).
    pub fn update_split(env: Env, recipients: Vec<Recipient>) -> Result<(), Error> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&ADMIN)
            .ok_or(Error::NotInitialized)?;
        admin.require_auth();
        validate_split(&recipients)?;
        env.storage().instance().set(&SPLIT, &recipients);
        Ok(())
    }

    pub fn get_split(env: Env) -> Vec<Recipient> {
        env.storage()
            .instance()
            .get(&SPLIT)
            .unwrap_or(Vec::new(&env))
    }

    pub fn get_token(env: Env) -> Option<Address> {
        env.storage().instance().get(&TOKEN)
    }

    /// (total amount ever split, number of payments)
    pub fn stats(env: Env) -> (i128, u64) {
        (
            env.storage().instance().get(&TOTAL).unwrap_or(0),
            env.storage().instance().get(&COUNT).unwrap_or(0),
        )
    }
}

fn validate_split(recipients: &Vec<Recipient>) -> Result<(), Error> {
    let n = recipients.len();
    if !(2..=5).contains(&n) {
        return Err(Error::InvalidSplit);
    }
    let mut sum: u32 = 0;
    for r in recipients.iter() {
        if r.bps == 0 {
            return Err(Error::InvalidSplit);
        }
        sum += r.bps;
    }
    if sum != 10_000 {
        return Err(Error::InvalidSplit);
    }
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::testutils::Address as _;

    fn setup() -> (Env, SplitPayClient<'static>, Address, Address, Address, Address) {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let creator = Address::generate(&env);
        let editor = Address::generate(&env);
        let platform = Address::generate(&env);
        let payer = Address::generate(&env);

        let token_admin = Address::generate(&env);
        let token_contract = env.register_stellar_asset_contract_v2(token_admin);
        let token_addr = token_contract.address();
        let token_client = token::StellarAssetClient::new(&env, &token_addr);
        token_client.mint(&payer, &1_000_000);

        let contract_id = env.register(SplitPay, ());
        let client = SplitPayClient::new(&env, &contract_id);
        let recipients = Vec::from_array(
            &env,
            [
                Recipient { address: creator.clone(), bps: 7000 },
                Recipient { address: editor.clone(), bps: 2000 },
                Recipient { address: platform.clone(), bps: 1000 },
            ],
        );
        client.initialize(&admin, &token_addr, &recipients);
        (env, client, payer, creator, editor, platform)
    }

    #[test]
    fn splits_payment_70_20_10() {
        let (env, client, payer, creator, editor, platform) = setup();
        let token_addr = client.get_token().unwrap();
        let token_client = token::Client::new(&env, &token_addr);

        client.pay(&payer, &100_000);

        assert_eq!(token_client.balance(&creator), 70_000);
        assert_eq!(token_client.balance(&editor), 20_000);
        assert_eq!(token_client.balance(&platform), 10_000);
        assert_eq!(token_client.balance(&payer), 900_000);
        assert_eq!(client.stats(), (100_000, 1));
    }

    #[test]
    fn remainder_goes_to_first_recipient() {
        let (env, client, payer, creator, editor, platform) = setup();
        let token_addr = client.get_token().unwrap();
        let token_client = token::Client::new(&env, &token_addr);

        // 101 stroops: editor 20, platform 10, creator 71 (incl. remainder)
        client.pay(&payer, &101);
        assert_eq!(token_client.balance(&creator), 71);
        assert_eq!(token_client.balance(&editor), 20);
        assert_eq!(token_client.balance(&platform), 10);
    }

    #[test]
    fn rejects_split_not_summing_to_100_percent() {
        let env = Env::default();
        env.mock_all_auths();
        let admin = Address::generate(&env);
        let token_admin = Address::generate(&env);
        let token_addr = env.register_stellar_asset_contract_v2(token_admin).address();
        let contract_id = env.register(SplitPay, ());
        let client = SplitPayClient::new(&env, &contract_id);
        let bad = Vec::from_array(
            &env,
            [
                Recipient { address: Address::generate(&env), bps: 5000 },
                Recipient { address: Address::generate(&env), bps: 4000 },
            ],
        );
        assert_eq!(
            client.try_initialize(&admin, &token_addr, &bad),
            Err(Ok(Error::InvalidSplit))
        );
    }
}
