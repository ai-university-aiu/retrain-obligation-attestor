# Retrain Obligation Attestor

Founder: D. R. Dison (https://www.linkedin.com/in/d-r-dison)

Checks that every model trained on data that had to be removed is recorded as retired, is no longer deployed, and has a replacement trained without that data.

**A passing check is not proof of erasure.** It shows only that the files you supplied agree. It does not delete data, retrain a model, take a model out of service, or prove that a model forgot anything. It states no legal requirement or deadline; the obligation is whatever your organization writes down.

## Status

Version 0.1.0. On one Linux machine, `cargo test` ran 17 tests and `cargo test --all-features` with `EMULATOR_TESTS=1` ran 19, all passing. Cloud adapters were tested against free emulators only, never a real cloud.

| Location | Read | Write (record) |
|---|---|---|
| Local file | tested | tested |
| `s3://` | tested on moto | tested on moto |
| `abfss://` | tested on Azurite (blob endpoint) | tested on Azurite |
| `gs://` | tested on fake-gcs-server | **untested** |

## Use

```
cargo build --release                      # local files only
cargo build --release --features cloud_storage

retrain_obligation_attestor record --ledger ledger.jsonl --event event.json
retrain_obligation_attestor check --obligation erasure.json --registry registry.json --ledger ledger.jsonl [--expected_head HASH] [--output_format text]
retrain_obligation_attestor verify_chain --ledger ledger.jsonl [--expected_head HASH]
```

Obligation file:

```json
{"schema_version":"1","obligation_identifier":"erasure_one","affected_snapshot_hashes":["sha256:aaaaaaaa"],"obligation_date":"2026-03-01"}
```

Registry export (you map your registry to this form):

```json
{"schema_version":"1","export_time":"2026-05-01T00:00:00Z","models":[
  {"model_identifier":"old_model","snapshot_hashes":["sha256:aaaaaaaa"],"status":"retired","deployed":false},
  {"model_identifier":"new_model","snapshot_hashes":["sha256:bbbbbbbb"],"status":"registered","deployed":true}]}
```

Events, recorded in order (`obligation_recorded`, then `replacement_recorded` and `retirement_recorded`):

```json
{"schema_version":"1","event_type":"obligation_recorded","obligation_identifier":"erasure_one","event_date":"2026-03-01","affected_snapshot_hashes":["sha256:aaaaaaaa"]}
{"schema_version":"1","event_type":"retirement_recorded","obligation_identifier":"erasure_one","event_date":"2026-04-01","model_identifier":"old_model"}
```

Snapshot hashes are written `name:lowercasehex` (8 to 128 digits), so that a difference in spelling cannot hide a model. JSON schemas for every file are in `schemas/`.

## What fails a check

A broken ledger chain, an unrecorded or changed obligation, an affected model that is not retired or still deployed, any model with no snapshot hashes, or no recorded replacement that is clean.

Exit codes: 0 success, 1 finding, 2 configuration or schema error, 3 unreadable input, 4 internal error.

## Limits

A model missing from the export cannot be seen. A hash chain does not reveal removal of its newest entries or a full rewrite, so keep the head hash elsewhere and pass `--expected_head`.

## Cloud settings

Standard platform environment settings are used. `STORAGE_EMULATOR_HOST` is for local Google emulators only: when set, no real credential is used. To run the emulator tests, start moto (port 5001), fake-gcs-server (4443) and Azurite (10000), then `EMULATOR_TESTS=1 cargo test --all-features`.

## Documents

The seven phase documents are in `docs/`, the paper in `paper/`, and the family rules in `CONSTITUTION.md`. Prior art was checked on 2026-12-24: lineage tools (MLflow, lakeFS, DataHub) show what a model was trained on; no free tool found holds the obligation and checks retirement. A search cannot prove absence.

License: Apache-2.0.
