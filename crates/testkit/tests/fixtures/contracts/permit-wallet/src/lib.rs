#![cfg_attr(not(feature = "dev"), no_std)]

//! A permit wallet and a nested-grant consumer, for live tests of auth-token
//! composition.
//!
//! The owner signs a [`PermitBody`] off chain. Anyone submits it to
//! [`SignedOp::execute_signed_op`], which checks the signature, consumes the
//! nonce, and returns a [`PermitGrant`] token for the requested ERC20. A
//! client forwards that token to the ERC20 in the same transaction.
//! [`PermitWallet::spend_nested`] consumes a grant whose payload holds
//! another grant, and forwards the child.

use thruput_erc20_permit_if::{ERC20PermitClient, PermitGrant};
use thruput_sdk::mintable::{AuthTokenPreimage, MintableType};
use thruput_sdk::signer::{Opaque, Signed};
use thruput_sdk::storage::Value;
use thruput_sdk::types::{Ed25519PublicKey, Ed25519Signature};
use thruput_sdk::*;
use thruput_signed_op::{Operation, SignedOp, SignedOpReplayCache};

thruput_sdk::declare_mock_contract!();

type PermitGrantPreimage = <PermitGrant as MintableType>::Preimage;

/// The body that the owner signs: let `spender` move up to `amount` of
/// `token`. Exported, so it is in the contract spec, and a client can encode
/// and sign it.
#[contract_type(export)]
pub struct PermitBody {
    pub token: ContractAddress,
    pub spender: ContractAddress,
    pub amount: i128,
}

/// A grant for this wallet that carries a permit for an ERC20.
#[contract_type]
pub struct NestedPermit {
    /// The permit that [`PermitWallet::spend_nested`] passes to the token.
    pub grant: Signed<PermitGrant>,
    pub receiver: ContractAddress,
    pub amount: i128,
}

#[contract_exception]
pub enum WalletError {
    AlreadyInitialized = 1,
    /// A nested grant that the caller did not mint.
    NotMintedByCaller = 2,
}

#[thruput_sdk::storage]
pub struct PermitWallet {
    owner: Value<Ed25519PublicKey>,
    replay: SignedOpReplayCache,
}

#[contract(client = PermitWalletClient, throws = WalletError)]
impl PermitWallet {
    /// Set the key whose signatures this wallet accepts.
    pub fn initialize(&mut self, owner: &Ed25519PublicKey) {
        if self.owner.try_get().none_if_missing().is_some() {
            throw(WalletError::AlreadyInitialized);
        }
        self.owner.set(owner);
    }

    /// Consume a grant that the caller minted, then pass the permit inside it
    /// to `token`.
    pub fn spend_nested(&mut self, token: &ContractAddress, auth: Signed<NestedPermit>) {
        let (nested, minter) = auth.consume();
        if minter != get_caller() {
            throw(WalletError::NotMintedByCaller);
        }
        ERC20PermitClient::new(token).transfer_from_signed(
            nested.grant,
            &nested.receiver,
            nested.amount,
        );
    }
}

#[contract]
impl SignedOp for PermitWallet {
    fn execute_signed_op(&mut self, op: Operation, signature: &Ed25519Signature) -> Signed<Opaque> {
        let request: PermitBody = self.replay.consume(&op, signature, &self.owner.get());
        // The owner names the token in the signed body, so the submitter
        // cannot point the grant at another token.
        let node = thruput_sdk::mintable::build_auth_token_node::<PermitGrant>(AuthTokenPreimage {
            consumer: request.token,
            data: PermitGrantPreimage {
                spender: request.spender,
                amount: request.amount,
            },
        });
        // A client forwards the token in this transaction.
        thruput_sdk::signer::mint_opaque_auth_token(
            thruput_sdk::block::get_block_height(),
            &thruput_sdk::mintable::encode_auth_token_node(&node),
        )
    }
}
