//! The version of this build.

/// The release version and the build identifier, such as `0.1.0+1a2b3c4d5e6f`.
pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "+", env!("YA_LINE_BUILD_ID"));
