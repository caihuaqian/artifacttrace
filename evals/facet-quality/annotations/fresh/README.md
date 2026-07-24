# Fresh calibration framework

`fixtures/fresh/manifest.json` freezes 48 acquisition slots (32 dev, 16 locked). All slots initially have `source_acquisition_status=pending` and intentionally contain no source claims or labels.

Inputs for packet generation are created later by a controlled materialization step:

- canonical cases JSONL: one row per acquired slot, including `slot_id` and canonical semantic case fields;
- frozen base JSONL: one row per acquired slot with `slot_id`, `base_summary`, and `base_facets`;
- the corresponding manifest status must be `materialized`.

Example (paths are illustrative):

```bash
python3 evals/facet-quality/annotations/fresh/validate_split.py \
  --manifest evals/facet-quality/fixtures/fresh/manifest.json

python3 evals/facet-quality/annotations/fresh/generate_packets.py \
  --manifest evals/facet-quality/fixtures/fresh/manifest.json \
  --cases /private/materialized/cases.jsonl \
  --frozen-base /private/materialized/frozen-base.jsonl \
  --phase a --output /private/run-001/packets-a

# B1: evidence-only, with no producer emission fields.
python3 evals/facet-quality/annotations/fresh/generate_packets.py \
  --manifest evals/facet-quality/fixtures/fresh/manifest.json \
  --cases /private/materialized/cases.jsonl --frozen-base /private/materialized/frozen-base.jsonl \
  --phase b1 --output /private/run-001/packets-b1

# B2: only after adjudicated B1 gold is locked.
python3 evals/facet-quality/annotations/fresh/generate_packets.py \
  --manifest evals/facet-quality/fixtures/fresh/manifest.json \
  --cases /private/materialized/cases.jsonl --frozen-base /private/materialized/frozen-base.jsonl \
  --phase b2 --gold-lock-manifest /private/run-001/b1-gold-lock.json \
  --output /private/run-001/packets-b2
```

Phase-B on any locked case fails unless the administrator supplies the explicit post-gate unlock flag. Phase B is two separate blinded rounds: B1 receives no producer fields and creates runtime-conditioned `source_candidate_facts` plus base/existing relations; after independent adjudication and hash lock, B2 receives the authoritative 0–3 `facets` output and scores hard gates/quality without changing B1 gold. Use `phase-b1-gold.schema.json`/`phase-b1.template.json`, then `phase-b2-output-quality.schema.json`/`phase-b2.template.json`; the unsuffixed phase-B files are historical v1 only. Output directories must not already exist. `private-mapping.jsonl` is not a public annotation packet.

Run stdlib tests:

```bash
python3 -m unittest discover -s evals/facet-quality/annotations/fresh/tests -v
```
