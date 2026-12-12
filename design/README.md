# Design

Internal notes for maintainers: the decisions, the threat model and the fuzzing runs. Not published
on the docs site.

- `decisions/`: one file per decision (`0001-<slug>.md`): context, decision, consequences.
- `threat-model.md`: required for security-sensitive packages before a release. What the package
  does about each threat, and the evidence for it.
- `fuzzing.md`: the fuzz targets, one per parser of untrusted input, and the recorded runs.

## Release checklist

- Build and run every target in [Fuzzing](fuzzing.md) on the release candidate commit. Record the
  results in that document before publishing.
