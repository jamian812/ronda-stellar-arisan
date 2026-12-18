#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::Address as _,
    token::{StellarAssetClient, TokenClient},
    Address, Env, String, Vec,
};

struct Setup {
    env: Env,
    client: RondaClient<'static>,
    token: TokenClient<'static>,
    members: Vec<Address>,
}

fn setup(member_count: u32, contribution: i128, balance: i128) -> Setup {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(admin.clone());
    let token = TokenClient::new(&env, &sac.address());
    let token_admin = StellarAssetClient::new(&env, &sac.address());

    let contract_id = env.register(Ronda, ());
    let client = RondaClient::new(&env, &contract_id);
    client.initialize(&sac.address());

    let mut members = Vec::new(&env);
    for _ in 0..member_count {
        let member = Address::generate(&env);
        token_admin.mint(&member, &balance);
        members.push_back(member);
    }

    let organizer = members.get(0).unwrap();
    client.create_circle(
        &organizer,
        &String::from_str(&env, "Arisan RT 05"),
        &members,
        &contribution,
    );

    Setup {
        env,
        client,
        token,
        members,
    }
}

#[test]
fn full_rotation_pays_everyone_once() {
    // 3 members, 100 per round, everyone starts with 300.
    let s = setup(3, 100, 300);

    for round in 0..3u32 {
        for member in s.members.iter() {
            s.client.contribute(&0, &member);
        }
        let circle = s.client.get_circle(&0);
        assert_eq!(circle.round, round + 1);
        assert_eq!(circle.paid_count, 0);
        // Recipient of this round: paid 100*(round+1), received 300 once.
        let recipient = s.members.get(round).unwrap();
        assert_eq!(
            s.token.balance(&recipient),
            300 - 100 * (round as i128 + 1) + 300
        );
    }

    let circle = s.client.get_circle(&0);
    assert!(circle.finished);
    // Everyone contributed 300 total and received 300 once: back to start,
    // and the contract escrow is empty.
    for member in s.members.iter() {
        assert_eq!(s.token.balance(&member), 300);
    }
}

#[test]
fn pot_is_escrowed_until_round_completes() {
    let s = setup(3, 100, 300);
    let m0 = s.members.get(0).unwrap();
    let m1 = s.members.get(1).unwrap();

    s.client.contribute(&0, &m0);
    s.client.contribute(&0, &m1);

    // Two contributions in, nobody paid out yet.
    assert_eq!(s.token.balance(&m0), 200);
    assert!(s.client.has_paid(&0, &0, &m0));
    assert!(!s.client.has_paid(&0, &0, &s.members.get(2).unwrap()));
    let circle = s.client.get_circle(&0);
    assert_eq!(circle.paid_count, 2);
    assert_eq!(circle.round, 0);
}

#[test]
fn double_contribution_is_rejected() {
    let s = setup(2, 50, 500);
    let m0 = s.members.get(0).unwrap();
    s.client.contribute(&0, &m0);
    let result = s.client.try_contribute(&0, &m0);
    assert_eq!(result, Err(Ok(Error::AlreadyPaidThisRound)));
}

#[test]
fn non_member_cannot_contribute() {
    let s = setup(2, 50, 500);
    let outsider = Address::generate(&s.env);
    let result = s.client.try_contribute(&0, &outsider);
    assert_eq!(result, Err(Ok(Error::NotAMember)));
}

#[test]
fn finished_circle_rejects_contributions() {
    let s = setup(2, 50, 500);
    for _ in 0..2 {
        for member in s.members.iter() {
            s.client.contribute(&0, &member);
        }
    }
    assert!(s.client.get_circle(&0).finished);
    let m0 = s.members.get(0).unwrap();
    let result = s.client.try_contribute(&0, &m0);
    assert_eq!(result, Err(Ok(Error::CircleFinished)));
}

#[test]
fn invalid_circles_are_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let sac = env.register_stellar_asset_contract_v2(admin);
    let client = RondaClient::new(&env, &env.register(Ronda, ()));
    client.initialize(&sac.address());

    let a = Address::generate(&env);
    let b = Address::generate(&env);
    let name = String::from_str(&env, "x");

    // One member.
    let one = Vec::from_array(&env, [a.clone()]);
    assert_eq!(
        client.try_create_circle(&a, &name, &one, &100),
        Err(Ok(Error::TooFewMembers))
    );
    // Duplicate member.
    let dup = Vec::from_array(&env, [a.clone(), a.clone()]);
    assert_eq!(
        client.try_create_circle(&a, &name, &dup, &100),
        Err(Ok(Error::DuplicateMember))
    );
    // Zero contribution.
    let two = Vec::from_array(&env, [a.clone(), b.clone()]);
    assert_eq!(
        client.try_create_circle(&a, &name, &two, &0),
        Err(Ok(Error::InvalidContribution))
    );
    // Double initialize.
    assert_eq!(
        client.try_initialize(&sac.address()),
        Err(Ok(Error::AlreadyInitialized))
    );
}
