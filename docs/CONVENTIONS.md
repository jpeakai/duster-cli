# Documentation Conventions

How this repository organises its documentation.
Agents and humans: consult this before creating, moving, or renaming any doc.

## Dialect

Lines marked *(defaulted)* come from the `standard` preset and are the Maintainer's to veto.
Unmarked lines describe what the repo already did.

- **Flavour:** standard
- **Docs taxonomy:** flat topic files under `docs/`, kebab-case *(defaulted; only this file exists so far)*. The README carries the user-facing reference until it outgrows two screens.
- **Glossary:** `GLOSSARY.md` at root in the librarian glossary shape: relationship diagram, one alphabetical H2 per Title Case term, new terms added in the same change *(defaulted)*.
- **ADR layout:** single-file `ADRs.md` log at root, superseded records in a sibling `ADRs-superseded.md` *(defaulted; the surface does not exist yet, create it with `/adr setup`)*.
- **Agent files:** `AGENTS.md` canonical at root; the `CLAUDE.md` beside it holds only `@AGENTS.md`. No nested pairs: no subtree has rules of its own.
- **Changelog:** Keep a Changelog at root, SemVer.
- **Ticketing:** `TICKETING.md` at root; GitHub issues, prefix `DSTR-`.
- **Proposals/RFCs:** not used.

## Layout map

Path, what belongs there, who reads it, when it changes.
This table is the misplacement oracle: content that does not match its row's charter is misfiled.

| Path | Charter (what belongs here) | Audience | Changes when |
|------|-----------------------------|----------|--------------|
| `README.md` | What duster is, install, usage and flag reference, routing onward | Users | Behaviour or entry points change |
| `CONTRIBUTING.md` | Setup, the validation gate, pull request size, release steps | Contributors | The development workflow changes |
| `CODING_STANDARDS.md` | How code is written: the baseline tenets and the tool enforcing each, dependency policy, testing style | Contributors and Agents | A coding convention is adopted or retired |
| `TICKETING.md` | How work is tracked: issue prefix, branches, pull requests, cleanup | Contributors and Agents | The ticketing workflow changes |
| `AGENTS.md` | Agent commands, layout, hard boundaries and pointers; no restated conventions | Agents | Commands or hard boundaries change |
| `CLAUDE.md` | Exactly `@AGENTS.md`, nothing else | Claude Code | Never |
| `ADRs.md` | Accepted decisions and their lenses *(missing: run `/adr setup`)* | Both | A binding decision is made |
| `GLOSSARY.md` | Ubiquitous language: one canonical term per concept | Both | A domain term enters code or conversation |
| `CHANGELOG.md` | What changed in each release, for someone upgrading | Users | Anything a user would notice ships |
| `SECURITY.md` | How to report a vulnerability *(missing)* | Users | The reporting route changes |
| `LICENSE` | The licence text | Everyone | Never |
| `docs/CONVENTIONS.md` | This file: the documentation dialect | Both | A doc is added, moved or re-chartered |
| `examples/presets/` | Runnable preset files that double as format reference | Users | A preset key is added or changes meaning |
| `src/agentskill.md` | Not repository documentation: the agent skill compiled into the binary and printed by `duster agentskill` | Agents using the CLI | A flag, the JSON contract or an exit code changes |
| `.github/` | Workflows and Dependabot config | CI | The pipeline changes |

## Naming

- Root meta-files: UPPERCASE (`README.md`, `CONTRIBUTING.md`, `CODING_STANDARDS.md`).
- Inside `docs/`: lowercase kebab-case, except this file.
- Point-in-time docs (findings, session notes): suffix `-YYYY-MM-DD`.

## Pointers

- ADR surface: `ADRs.md` (not created yet)
- Docs site source: none
- Glossary: `GLOSSARY.md`
- Ticketing: `TICKETING.md`

## Required cross-links

- Root AGENTS.md to this file.
- Root AGENTS.md to the ADR surface, once it exists, with "check existing decisions before raising an open question, and skip superseded ones".
- Root AGENTS.md to GLOSSARY.md with both standing instructions: use canonical terms for all naming; add new domain terms in the same change.
- README to CONTRIBUTING.
- CONTRIBUTING to CODING_STANDARDS.md, and root AGENTS.md to CODING_STANDARDS.md.
- CONTRIBUTING and root AGENTS.md to TICKETING.md.

## Split/merge triggers

- The README's usage and flag reference moves to `docs/usage.md` when the README passes two screens of reference or ten topics.
- `ADRs.md` becomes file-per-decision when it passes about 15 decisions.
- A second language entering the repo gets its own section in `CODING_STANDARDS.md`.
