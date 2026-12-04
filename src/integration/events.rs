use crate::NewRevision;

/// The revisions of an update were stored (the PHP package's `revisionable.saved`).
#[derive(Debug, Clone)]
pub struct RevisionsSaved<M> {
    /// The model as it is after the update.
    pub model: M,
    /// The stored revisions.
    pub revisions: Vec<NewRevision>,
}

/// The creation of a model was stored (the PHP package's `revisionable.created`).
#[derive(Debug, Clone)]
pub struct RevisionCreated<M> {
    /// The created model.
    pub model: M,
    /// The stored revision.
    pub revision: NewRevision,
}

/// The deletion of a model was stored (the PHP package's `revisionable.deleted`).
#[derive(Debug, Clone)]
pub struct RevisionDeleted<M> {
    /// The deleted model.
    pub model: M,
    /// The stored revision.
    pub revision: NewRevision,
}
