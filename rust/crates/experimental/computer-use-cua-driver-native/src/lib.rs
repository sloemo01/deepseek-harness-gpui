//! Computer use through trycua's Cua Driver Rust SDK.
//!
//! The SDK runs in a helper program of DSH's application bundle
//! (`rust/computer-use`), because it needs a main thread of its own and its
//! memory is given back when it is not used. This crate owns the connection
//! ([`helper`]), the user's consent for each application ([`access`]), the
//! tools offered to the model ([`catalog`], [`steps`], [`windows`]) and the
//! provider that joins them ([`provider`]).

pub mod access;
mod brief;
pub mod catalog;
mod drawing;
mod gestures;
pub mod helper;
pub mod interrupt;
mod looks;
mod marks;
pub mod modelling;
mod observation;
mod outcome;
pub mod provider;
mod retries;
mod risky;
pub mod rollout;
mod text_marks;
pub use provider::{apps, live};
pub mod grants;
mod steps;
pub mod timing;
mod windows;
