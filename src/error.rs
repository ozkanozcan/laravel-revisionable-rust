/// An error from the framework-independent part of the crate.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The model's key does not fit the `revisionable_id` column, which holds an unsigned 64-bit integer.
    #[error("revisions keep integer keys only, but the key `{0}` is not one")]
    UnsupportedKey(String),
}
