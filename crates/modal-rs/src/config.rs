//! Configuration management for Modal.
//!
//! This module re-exports the configuration types and functions from the internal
//! utils module for public use in CLI and other tools.

pub use crate::utils::config::{
    ModalConfig, ModalProfile, activate_profile, get_active_profile_name, get_config_path,
    list_profiles, read_modal_config, set_default_environment,
};
