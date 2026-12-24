# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project follows
[Semantic Versioning](https://semver.org/) (0.x releases may change the API between minor versions).

## [0.3.2] - 2026-12-25

### Changed

- Accept Laravel Rust 0.5 as well as 0.3 to 0.4 (`laravel-rust = ">=0.3, <0.6"`). No code changes; the package builds
  and its tests pass on 0.5.

## [0.3.1] - 2026-12-18

### Changed

- The `laravel` feature now accepts Laravel Rust 0.4 as well as 0.3 (`laravel-rust = ">=0.3, <0.5"`). No
  code changes; the package builds and its tests pass on 0.4.

## [0.3.0] - 2026-12-09

### Changed

- Requires Laravel Rust 0.3 (`laravel-rust = "0.3"`), which replaced sqlx with its own database drivers. The
  integration uses the renamed `laravel::db` types (`Transaction`, `Connection`, `Row`). Applications on Laravel
  Rust 0.2 or older stay on the previous release of this package.

## [0.2.0] - 2026-12-05

### Changed

- **Breaking:** the `laravel` feature now requires Laravel Rust 0.2 (`laravel-rust = "0.2"`). Laravel Rust
  0.2 changed how embedded migrations are declared, so this release no longer builds against 0.1. Applications
  on Laravel Rust 0.1 stay on the previous release. The framework-independent core is unchanged.

## [0.1.0] - 2026-12-03

### Added

- `RevisionOptions`: the per-model switches of `venturecraft/revisionable` (`enabled`, `creations_enabled`,
  `force_delete_enabled`, `keep`, `dont_keep`, `history_limit`, `cleanup`, formatted fields and names, null and unknown
  strings, `disable_field`), with the PHP precedence (`keep` wins over `dont_keep`).
- Planning of what to store (`plan_update`, `plan_created`, `plan_force_deleted`): changed revisionable columns only, the
  history limit and the cleanup of the oldest revisions, additional fields, JSON normalization (`normalize_json`).
- Field formatters (`format_value`): `string`, `boolean`, `options`, `datetime` (PHP date formats) and `isEmpty`.
- Display helpers (`field_name`, `display_value`, `is_related_key`) and `RelatedValue`.
- Laravel Rust integration behind the `laravel` feature: `RevisionableServiceProvider` (config section, `revisions`
  migration), `Revision` model, the `Revisionable` trait, `listen::<Model>` (listeners for the model's created, updated
  and deleted events), `record_update`, `record_created`, `record_deleted`, `without_revisions`, `with_user`,
  `current_user_id`, the `RecordRevisionUser` middleware, the `RevisionsSaved`, `RevisionCreated` and `RevisionDeleted`
  events, `revision_history`, `class_revision_history`, and on `Revision`: `field_name`, `display_old_value`,
  `display_new_value`, `user_responsible`, `history_of`.
- Related names for foreign keys through `Related`, accessors through `Revisionable::revision_accessor`.
- `REVISIONABLE_ENABLED` and `REVISIONABLE_ADDITIONAL_FIELDS` configuration.
- `sqlite` (default), `postgres` and `mysql` backend features.
- NOTICE with the `venturecraft/revisionable` copyright and license text.
