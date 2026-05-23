//! End-to-end tests for the policy registry precompile over Base node RPC.

mod common;

use alloy_primitives::Address;
use alloy_signer_local::PrivateKeySigner;
use alloy_sol_types::SolCall;
use base_common_precompiles::{IPolicyRegistry, PolicyRegistryStorage};
use devnet::{
    B20PrecompileClient,
    config::{ANVIL_ACCOUNT_5, ANVIL_ACCOUNT_6, ANVIL_ACCOUNT_7, ANVIL_ACCOUNT_8},
};
use eyre::{Result, WrapErr};

// --- read helpers ---

/// Predicts the policy ID that a `createPolicy(admin, policy_type)` call would return,
/// without committing state (uses `eth_call` simulation).
async fn predict_policy_id(
    client: &B20PrecompileClient<'_>,
    admin: Address,
    policy_type: IPolicyRegistry::PolicyType,
) -> Result<u64> {
    let out = client
        .call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall { admin, policyType: policy_type },
        )
        .await?;
    IPolicyRegistry::createPolicyCall::abi_decode_returns(out.as_ref())
        .wrap_err("Failed to predict policy ID via createPolicy simulation")
}

async fn read_is_authorized(
    client: &B20PrecompileClient<'_>,
    policy_id: u64,
    account: Address,
) -> Result<bool> {
    let out = client
        .call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::isAuthorizedCall { policyId: policy_id, account },
        )
        .await?;
    IPolicyRegistry::isAuthorizedCall::abi_decode_returns(out.as_ref())
        .wrap_err("Failed to decode isAuthorized")
}

async fn read_policy_exists(
    client: &B20PrecompileClient<'_>,
    policy_id: u64,
) -> Result<bool> {
    let out = client
        .call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::policyExistsCall { policyId: policy_id },
        )
        .await?;
    IPolicyRegistry::policyExistsCall::abi_decode_returns(out.as_ref())
        .wrap_err("Failed to decode policyExists")
}

async fn read_policy_admin(client: &B20PrecompileClient<'_>, policy_id: u64) -> Result<Address> {
    let out = client
        .call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::policyAdminCall { policyId: policy_id },
        )
        .await?;
    IPolicyRegistry::policyAdminCall::abi_decode_returns(out.as_ref())
        .wrap_err("Failed to decode policyAdmin")
}

async fn read_pending_policy_admin(
    client: &B20PrecompileClient<'_>,
    policy_id: u64,
) -> Result<Address> {
    let out = client
        .call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::pendingPolicyAdminCall { policyId: policy_id },
        )
        .await?;
    IPolicyRegistry::pendingPolicyAdminCall::abi_decode_returns(out.as_ref())
        .wrap_err("Failed to decode pendingPolicyAdmin")
}

// --- existing test ---

/// `policyExists(0)` returns `true` once the Beryl fork is active.
#[tokio::test]
async fn test_policy_registry_policy_exists() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let caller = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key)
        .wrap_err("Failed to parse devnet private key")?;
    common::wait_for_balance(&provider, caller.address()).await?;

    let client = B20PrecompileClient::new(&provider, &caller, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let output = client
        .call(PolicyRegistryStorage::ADDRESS, IPolicyRegistry::policyExistsCall { policyId: 0 })
        .await?;
    let result = IPolicyRegistry::policyExistsCall::abi_decode_returns(output.as_ref())
        .wrap_err("Failed to decode policyExists")?;

    assert!(result, "policyExists(0) should return true after Beryl activation");

    Ok(())
}

// --- lifecycle tests ---

/// Creates an ALLOWLIST policy, adds a member via `updateAllowlist`, and checks `isAuthorized`.
///
/// Verifies that the member is authorized and a non-member is not.
#[tokio::test]
async fn test_create_allowlist_policy_and_authorize() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    let member = ANVIL_ACCOUNT_7.address;
    let non_member = ANVIL_ACCOUNT_8.address;
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let policy_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::ALLOWLIST).await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::ALLOWLIST,
            },
            "createPolicy(ALLOWLIST)",
        )
        .await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::updateAllowlistCall {
                policyId: policy_id,
                allowed: true,
                accounts: vec![member],
            },
            "updateAllowlist(add member)",
        )
        .await?;

    assert!(
        read_is_authorized(&client, policy_id, member).await?,
        "allowlist member should be authorized",
    );
    assert!(
        !read_is_authorized(&client, policy_id, non_member).await?,
        "non-member should not be authorized on allowlist policy",
    );

    Ok(())
}

/// Creates a BLOCKLIST policy, adds a member via `updateBlocklist`, and checks `isAuthorized`.
///
/// Verifies that the blocked account is not authorized while an unlisted account is.
#[tokio::test]
async fn test_create_blocklist_policy_and_block() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    let blocked = ANVIL_ACCOUNT_7.address;
    let non_blocked = ANVIL_ACCOUNT_8.address;
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let policy_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::BLOCKLIST).await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::BLOCKLIST,
            },
            "createPolicy(BLOCKLIST)",
        )
        .await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::updateBlocklistCall {
                policyId: policy_id,
                blocked: true,
                accounts: vec![blocked],
            },
            "updateBlocklist(add blocked)",
        )
        .await?;

    assert!(
        !read_is_authorized(&client, policy_id, blocked).await?,
        "blocklisted account should not be authorized",
    );
    assert!(
        read_is_authorized(&client, policy_id, non_blocked).await?,
        "non-blocked account should be authorized on blocklist policy",
    );

    Ok(())
}

/// Creates an ALLOWLIST policy with pre-populated members via `createPolicyWithAccounts`.
///
/// Verifies that pre-seeded members are authorized and non-members are not, without
/// a separate `updateAllowlist` call.
#[tokio::test]
async fn test_create_policy_with_accounts() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    let pre_seeded = ANVIL_ACCOUNT_7.address;
    let non_member = ANVIL_ACCOUNT_8.address;
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let policy_id = predict_policy_id(
        &client,
        admin.address(),
        IPolicyRegistry::PolicyType::ALLOWLIST,
    )
    .await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyWithAccountsCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::ALLOWLIST,
                accounts: vec![pre_seeded],
            },
            "createPolicyWithAccounts(ALLOWLIST, [pre_seeded])",
        )
        .await?;

    assert!(
        read_is_authorized(&client, policy_id, pre_seeded).await?,
        "pre-seeded member should be authorized immediately after createPolicyWithAccounts",
    );
    assert!(
        !read_is_authorized(&client, policy_id, non_member).await?,
        "non-seeded account should not be authorized",
    );

    Ok(())
}

/// Adds then removes a member from an ALLOWLIST policy via `updateAllowlist`.
///
/// Verifies that authorization follows the membership state: authorized after add,
/// not authorized after remove.
#[tokio::test]
async fn test_update_allowlist_remove_member() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    let member = ANVIL_ACCOUNT_7.address;
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let policy_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::ALLOWLIST).await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::ALLOWLIST,
            },
            "createPolicy(ALLOWLIST)",
        )
        .await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::updateAllowlistCall {
                policyId: policy_id,
                allowed: true,
                accounts: vec![member],
            },
            "updateAllowlist(add)",
        )
        .await?;

    assert!(
        read_is_authorized(&client, policy_id, member).await?,
        "member should be authorized after add",
    );

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::updateAllowlistCall {
                policyId: policy_id,
                allowed: false,
                accounts: vec![member],
            },
            "updateAllowlist(remove)",
        )
        .await?;

    assert!(
        !read_is_authorized(&client, policy_id, member).await?,
        "member should not be authorized after remove",
    );

    Ok(())
}

/// Blocks then unblocks an account on a BLOCKLIST policy via `updateBlocklist`.
///
/// Verifies that authorization follows the block state: not authorized after block,
/// authorized again after unblock.
#[tokio::test]
async fn test_update_blocklist_remove_member() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    let account = ANVIL_ACCOUNT_7.address;
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let policy_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::BLOCKLIST).await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::BLOCKLIST,
            },
            "createPolicy(BLOCKLIST)",
        )
        .await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::updateBlocklistCall {
                policyId: policy_id,
                blocked: true,
                accounts: vec![account],
            },
            "updateBlocklist(block)",
        )
        .await?;

    assert!(
        !read_is_authorized(&client, policy_id, account).await?,
        "account should not be authorized after block",
    );

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::updateBlocklistCall {
                policyId: policy_id,
                blocked: false,
                accounts: vec![account],
            },
            "updateBlocklist(unblock)",
        )
        .await?;

    assert!(
        read_is_authorized(&client, policy_id, account).await?,
        "account should be authorized again after unblock",
    );

    Ok(())
}

/// Stages then cancels an admin transfer by calling `stageUpdateAdmin` with `address(0)`.
///
/// Verifies that the pending slot is cleared and the original admin is unchanged.
#[tokio::test]
async fn test_cancel_staged_admin_transfer() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    let nominee = ANVIL_ACCOUNT_6.address;
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let policy_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::ALLOWLIST).await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::ALLOWLIST,
            },
            "createPolicy(ALLOWLIST)",
        )
        .await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::stageUpdateAdminCall { policyId: policy_id, newAdmin: nominee },
            "stageUpdateAdmin(nominee)",
        )
        .await?;

    assert_eq!(
        read_pending_policy_admin(&client, policy_id).await?,
        nominee,
        "pendingPolicyAdmin should be nominee after staging",
    );

    // Cancel by staging address(0).
    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::stageUpdateAdminCall {
                policyId: policy_id,
                newAdmin: Address::ZERO,
            },
            "stageUpdateAdmin(address(0)) to cancel",
        )
        .await?;

    assert_eq!(
        read_pending_policy_admin(&client, policy_id).await?,
        Address::ZERO,
        "pendingPolicyAdmin should be cleared after cancellation",
    );
    assert_eq!(
        read_policy_admin(&client, policy_id).await?,
        admin.address(),
        "policyAdmin should still be the original admin after cancellation",
    );

    Ok(())
}

/// Exercises the two-step admin transfer: `stageUpdateAdmin` then `finalizeUpdateAdmin`.
///
/// Verifies that `policyAdmin` updates to the new admin and the pending slot is cleared.
#[tokio::test]
async fn test_two_step_admin_transfer() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    let new_admin =
        PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_6.private_key).wrap_err("new_admin key")?;
    common::wait_for_balance(&provider, admin.address()).await?;
    common::wait_for_balance(&provider, new_admin.address()).await?;

    let client_admin = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);
    let client_new_admin = B20PrecompileClient::new(&provider, &new_admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let policy_id =
        predict_policy_id(&client_admin, admin.address(), IPolicyRegistry::PolicyType::ALLOWLIST)
            .await?;

    client_admin
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::ALLOWLIST,
            },
            "createPolicy(ALLOWLIST)",
        )
        .await?;

    assert_eq!(
        read_policy_admin(&client_admin, policy_id).await?,
        admin.address(),
        "policyAdmin should be the creator after createPolicy",
    );

    client_admin
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::stageUpdateAdminCall {
                policyId: policy_id,
                newAdmin: new_admin.address(),
            },
            "stageUpdateAdmin",
        )
        .await?;

    assert_eq!(
        read_pending_policy_admin(&client_admin, policy_id).await?,
        new_admin.address(),
        "pendingPolicyAdmin should be set after stageUpdateAdmin",
    );

    client_new_admin
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::finalizeUpdateAdminCall { policyId: policy_id },
            "finalizeUpdateAdmin",
        )
        .await?;

    assert_eq!(
        read_policy_admin(&client_admin, policy_id).await?,
        new_admin.address(),
        "policyAdmin should be new_admin after finalizeUpdateAdmin",
    );
    assert_eq!(
        read_pending_policy_admin(&client_admin, policy_id).await?,
        Address::ZERO,
        "pendingPolicyAdmin should be cleared after finalizeUpdateAdmin",
    );

    Ok(())
}

/// Creates a policy and calls `renounceAdmin`, verifying `policyAdmin` becomes the zero address.
#[tokio::test]
async fn test_renounce_admin() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let policy_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::ALLOWLIST).await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::ALLOWLIST,
            },
            "createPolicy(ALLOWLIST)",
        )
        .await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::renounceAdminCall { policyId: policy_id },
            "renounceAdmin",
        )
        .await?;

    assert_eq!(
        read_policy_admin(&client, policy_id).await?,
        Address::ZERO,
        "policyAdmin should be zero address after renounceAdmin",
    );

    Ok(())
}

/// Verifies `policyExists` returns true for a user-created policy and false for an unknown ID.
///
/// Complements the built-in sentinel check in `test_policy_registry_policy_exists`.
#[tokio::test]
async fn test_policy_exists_for_created_policy() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let policy_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::ALLOWLIST).await?;

    assert!(
        !read_policy_exists(&client, policy_id).await?,
        "policyExists should return false before the policy is created",
    );

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::ALLOWLIST,
            },
            "createPolicy(ALLOWLIST)",
        )
        .await?;

    assert!(
        read_policy_exists(&client, policy_id).await?,
        "policyExists should return true after createPolicy",
    );

    Ok(())
}

/// Verifies `isAuthorized` on the built-in ALWAYS_ALLOW policy returns true for any account.
#[tokio::test]
async fn test_builtin_always_allow_policy() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let caller = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("key")?;
    common::wait_for_balance(&provider, caller.address()).await?;

    let client = B20PrecompileClient::new(&provider, &caller, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let always_allow_id = PolicyRegistryStorage::ALWAYS_ALLOW_ID;
    assert!(
        read_is_authorized(&client, always_allow_id, ANVIL_ACCOUNT_7.address).await?,
        "ALWAYS_ALLOW_ID should authorize any account",
    );
    assert!(
        read_is_authorized(&client, always_allow_id, ANVIL_ACCOUNT_8.address).await?,
        "ALWAYS_ALLOW_ID should authorize any account",
    );

    Ok(())
}

/// Verifies `isAuthorized` on the built-in ALWAYS_BLOCK policy returns false for any account.
#[tokio::test]
async fn test_builtin_always_block_policy() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let caller = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("key")?;
    common::wait_for_balance(&provider, caller.address()).await?;

    let client = B20PrecompileClient::new(&provider, &caller, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    let always_block_id = PolicyRegistryStorage::ALWAYS_BLOCK_ID;
    assert!(
        !read_is_authorized(&client, always_block_id, ANVIL_ACCOUNT_7.address).await?,
        "ALWAYS_BLOCK_ID should not authorize any account",
    );
    assert!(
        !read_is_authorized(&client, always_block_id, ANVIL_ACCOUNT_8.address).await?,
        "ALWAYS_BLOCK_ID should not authorize any account",
    );

    Ok(())
}

/// Verifies that `updateAllowlist` and `updateBlocklist` accept multiple accounts in one call.
///
/// Uses a three-account batch to confirm the precompile applies bulk membership updates
/// atomically: all three are authorized (or not) after a single transaction.
#[tokio::test]
async fn test_batch_membership_update() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    let batch = vec![ANVIL_ACCOUNT_6.address, ANVIL_ACCOUNT_7.address, ANVIL_ACCOUNT_8.address];
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    // -- ALLOWLIST batch --
    let allowlist_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::ALLOWLIST).await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::ALLOWLIST,
            },
            "createPolicy(ALLOWLIST)",
        )
        .await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::updateAllowlistCall {
                policyId: allowlist_id,
                allowed: true,
                accounts: batch.clone(),
            },
            "updateAllowlist(batch add 3)",
        )
        .await?;

    for &addr in &batch {
        assert!(
            read_is_authorized(&client, allowlist_id, addr).await?,
            "all batch members should be authorized after bulk updateAllowlist",
        );
    }

    // -- BLOCKLIST batch --
    let blocklist_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::BLOCKLIST).await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::BLOCKLIST,
            },
            "createPolicy(BLOCKLIST)",
        )
        .await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::updateBlocklistCall {
                policyId: blocklist_id,
                blocked: true,
                accounts: batch.clone(),
            },
            "updateBlocklist(batch block 3)",
        )
        .await?;

    for &addr in &batch {
        assert!(
            !read_is_authorized(&client, blocklist_id, addr).await?,
            "all batch members should be blocked after bulk updateBlocklist",
        );
    }

    Ok(())
}

/// Verifies that `policyAdmin` and `pendingPolicyAdmin` return correct values after policy
/// creation, and that the policy ID counter advances after each creation.
#[tokio::test]
async fn test_policy_views() -> Result<()> {
    let (_devnet, provider) = common::start_beryl_devnet().await?;
    let admin = PrivateKeySigner::from_bytes(&ANVIL_ACCOUNT_5.private_key).wrap_err("admin key")?;
    common::wait_for_balance(&provider, admin.address()).await?;

    let client = B20PrecompileClient::new(&provider, &admin, common::L2_CHAIN_ID)
        .with_receipt_timeout(common::TX_RECEIPT_TIMEOUT);

    // Snapshot the predicted policy ID before any creation.
    let predicted_id =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::ALLOWLIST).await?;

    client
        .send_call(
            PolicyRegistryStorage::ADDRESS,
            IPolicyRegistry::createPolicyCall {
                admin: admin.address(),
                policyType: IPolicyRegistry::PolicyType::ALLOWLIST,
            },
            "createPolicy(ALLOWLIST)",
        )
        .await?;

    assert_eq!(
        read_policy_admin(&client, predicted_id).await?,
        admin.address(),
        "policyAdmin should match the admin set at creation",
    );

    assert_eq!(
        read_pending_policy_admin(&client, predicted_id).await?,
        Address::ZERO,
        "pendingPolicyAdmin should be zero before any staging",
    );

    // The counter must have advanced so the next ID differs from the one we just created.
    let next_id_after =
        predict_policy_id(&client, admin.address(), IPolicyRegistry::PolicyType::ALLOWLIST).await?;
    assert_ne!(next_id_after, predicted_id, "nextPolicyId should advance after createPolicy",);

    Ok(())
}
