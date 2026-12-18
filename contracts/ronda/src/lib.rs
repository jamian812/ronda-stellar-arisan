//! Ronda — rotating savings circles (arisan) on Soroban.
//!
//! A *ronda* is the on-chain version of the informal rotating savings group
//! known across Southeast Asia as **arisan**: a fixed group of members each
//! contributes the same amount every round, and in each round the whole pot
//! is paid out to one member, rotating until everyone has received it once.
//!
//! Traditionally the pot is held by a trusted organizer with a paper ledger.
//! Ronda replaces both with a contract: contributions are escrowed by the
//! contract, the payout order is fixed at creation, and the pot is released
//! automatically the moment the last member of a round contributes. Nobody
//! — not even the organizer — can touch the escrowed funds.
//!
//! The contract is token-agnostic: it is initialized once with any SEP-41
//! token (native XLM's Stellar Asset Contract on testnet for the demo, a
//! stablecoin SAC in production).

#![no_std]

use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, token, Address, Env,
    String, Vec,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    CircleNotFound = 3,
    TooFewMembers = 4,
    InvalidContribution = 5,
    DuplicateMember = 6,
    NotAMember = 7,
    AlreadyPaidThisRound = 8,
    CircleFinished = 9,
}

/// One rotating savings circle.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Circle {
    /// Who created the circle. Informational only — the organizer has no
    /// special powers over escrowed funds.
    pub organizer: Address,
    /// Human-readable name, e.g. "Arisan Ibu-Ibu RT 05".
    pub name: String,
    /// Members in payout order: `members[round]` receives the pot in `round`.
    pub members: Vec<Address>,
    /// Fixed contribution per member per round, in token base units.
    pub contribution: i128,
    /// Current round, 0-based. Equals `members.len()` once finished.
    pub round: u32,
    /// How many members have contributed in the current round so far.
    pub paid_count: u32,
    /// True once every member has received the pot exactly once.
    pub finished: bool,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Token,
    CircleCount,
    Circle(u64),
    /// (circle_id, round, member) -> contributed?
    Paid(u64, u32, Address),
}

#[contractevent]
pub struct CircleCreated {
    #[topic]
    pub circle_id: u64,
    pub organizer: Address,
    pub members: u32,
    pub contribution: i128,
}

#[contractevent]
pub struct Contributed {
    #[topic]
    pub circle_id: u64,
    #[topic]
    pub member: Address,
    pub round: u32,
    pub amount: i128,
}

#[contractevent]
pub struct PotPaidOut {
    #[topic]
    pub circle_id: u64,
    #[topic]
    pub recipient: Address,
    pub round: u32,
    pub amount: i128,
}

#[contract]
pub struct Ronda;

#[contractimpl]
impl Ronda {
    /// Initialize the contract with the SEP-41 token circles will use.
    /// Can only be called once.
    pub fn initialize(env: Env, token: Address) -> Result<(), Error> {
        if env.storage().instance().has(&DataKey::Token) {
            return Err(Error::AlreadyInitialized);
        }
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage().instance().set(&DataKey::CircleCount, &0u64);
        Ok(())
    }

    /// Create a new circle. `members` is the payout order: in round `r` the
    /// pot goes to `members[r]`. There are exactly `members.len()` rounds,
    /// so everyone receives the pot exactly once.
    pub fn create_circle(
        env: Env,
        organizer: Address,
        name: String,
        members: Vec<Address>,
        contribution: i128,
    ) -> Result<u64, Error> {
        organizer.require_auth();
        Self::token(&env)?;

        if members.len() < 2 {
            return Err(Error::TooFewMembers);
        }
        if contribution <= 0 {
            return Err(Error::InvalidContribution);
        }
        for i in 0..members.len() {
            for j in (i + 1)..members.len() {
                if members.get(i) == members.get(j) {
                    return Err(Error::DuplicateMember);
                }
            }
        }

        let id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::CircleCount)
            .unwrap_or(0);
        let circle = Circle {
            organizer: organizer.clone(),
            name,
            members: members.clone(),
            contribution,
            round: 0,
            paid_count: 0,
            finished: false,
        };
        env.storage()
            .persistent()
            .set(&DataKey::Circle(id), &circle);
        env.storage()
            .instance()
            .set(&DataKey::CircleCount, &(id + 1));

        CircleCreated {
            circle_id: id,
            organizer,
            members: members.len(),
            contribution,
        }
        .publish(&env);

        Ok(id)
    }

    /// Contribute this round's fixed amount. When the last member of the
    /// round contributes, the full pot is paid out to this round's
    /// recipient in the same transaction and the circle advances.
    pub fn contribute(env: Env, circle_id: u64, member: Address) -> Result<(), Error> {
        member.require_auth();
        let token_id = Self::token(&env)?;

        let mut circle: Circle = env
            .storage()
            .persistent()
            .get(&DataKey::Circle(circle_id))
            .ok_or(Error::CircleNotFound)?;

        if circle.finished {
            return Err(Error::CircleFinished);
        }
        if !circle.members.contains(&member) {
            return Err(Error::NotAMember);
        }
        let paid_key = DataKey::Paid(circle_id, circle.round, member.clone());
        if env.storage().persistent().has(&paid_key) {
            return Err(Error::AlreadyPaidThisRound);
        }

        // Escrow this member's contribution.
        token::Client::new(&env, &token_id).transfer(
            &member,
            &env.current_contract_address(),
            &circle.contribution,
        );
        env.storage().persistent().set(&paid_key, &true);
        circle.paid_count += 1;

        Contributed {
            circle_id,
            member,
            round: circle.round,
            amount: circle.contribution,
        }
        .publish(&env);

        // Round complete: release the pot to this round's recipient.
        if circle.paid_count == circle.members.len() {
            let recipient = circle.members.get(circle.round).unwrap();
            let pot = circle.contribution * circle.members.len() as i128;
            token::Client::new(&env, &token_id).transfer(
                &env.current_contract_address(),
                &recipient,
                &pot,
            );
            PotPaidOut {
                circle_id,
                recipient,
                round: circle.round,
                amount: pot,
            }
            .publish(&env);

            circle.round += 1;
            circle.paid_count = 0;
            if circle.round == circle.members.len() {
                circle.finished = true;
            }
        }

        env.storage()
            .persistent()
            .set(&DataKey::Circle(circle_id), &circle);
        Ok(())
    }

    /// Read a circle's full state.
    pub fn get_circle(env: Env, circle_id: u64) -> Result<Circle, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Circle(circle_id))
            .ok_or(Error::CircleNotFound)
    }

    /// Total number of circles ever created.
    pub fn circle_count(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::CircleCount)
            .unwrap_or(0)
    }

    /// Has `member` already contributed in `round` of `circle_id`?
    pub fn has_paid(env: Env, circle_id: u64, round: u32, member: Address) -> bool {
        env.storage()
            .persistent()
            .has(&DataKey::Paid(circle_id, round, member))
    }

    /// The token this deployment escrows.
    pub fn token_id(env: Env) -> Result<Address, Error> {
        Self::token(&env)
    }

    fn token(env: &Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)
    }
}

mod test;
