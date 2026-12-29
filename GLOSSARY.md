# Glossary

The ubiquitous language for `duster-cli`.
Each term is written in Title Case wherever it is used, to mark it as this glossary's meaning rather than the plain-language one.
When a new domain term enters the code or the conversation, add it here in the same change.
Give it its own H2 and a place in the diagram.

```mermaid
flowchart LR
    MNT["Maintainer"]:::people
    AGT["Agent"]:::people

    REQ["Requirement"]:::rule
    GIM["Gitignore Mode"]:::rule
    SET["Setting"]:::rule

    ASK["Agent Skill"]:::info
    APS["Apparent Size"]:::info
    IGR["Ignored Root"]:::info
    REM["Remainder Row"]:::info
    SRT["Scan Root"]:::info

    SCN["Scan"]:::pipeline
    TRV["Tree View"]:::pipeline
    FLV["Flat View"]:::pipeline
    DCK["Doctor Check"]:::pipeline
    RLB["Release Build"]:::pipeline
    SRB["Source Build"]:::pipeline

    DIA["Dialect"]:::record
    DRC["Decision Record"]:::record
    PRE["Preset"]:::record

    MNT -- states --> REQ
    REQ -- binds --> AGT
    DRC -- records --> REQ
    DIA -- declares where --> DRC
    ASK -- instructs --> AGT
    PRE -- stores --> SET
    SET -- configures --> SCN
    GIM -- is a kind of --> SET
    APS -- is chosen by --> SET
    SCN -- starts at --> SRT
    IGR -- is a kind of --> SRT
    GIM -- filters --> SCN
    SCN -- renders as --> TRV
    SCN -- renders as --> FLV
    TRV -- closes with --> REM
    DCK -- inspects --> PRE
    RLB -- ships --> ASK
    SRB -- updates only by force to --> RLB

    classDef people    fill:#1e40af,stroke:#93c5fd,color:#fff,stroke-width:2px
    classDef info      fill:#92400e,stroke:#fcd34d,color:#fff,stroke-width:2px
    classDef rule      fill:#6d28d9,stroke:#c4b5fd,color:#fff,stroke-width:2px
    classDef forbidden fill:#b91c1c,stroke:#fca5a5,color:#fff,stroke-width:2px
    classDef pipeline  fill:#047857,stroke:#6ee7b7,color:#fff,stroke-width:2px
    classDef record    fill:#334155,stroke:#cbd5e1,color:#fff,stroke-width:2px
```

## Agent

An AI coding assistant working in this repo, such as Claude Code or Codex.
Every Agent is bound by the instructions in [AGENTS.md](AGENTS.md).

## Agent Skill

The instructions for an Agent using the CLI, compiled into the binary from `src/agentskill.md` and printed by `duster agentskill`.

## Apparent Size

A file's length in bytes, as opposed to the disk blocks it occupies.
The `apparent` Setting switches a Scan to it.

## Decision Record

One accepted decision in the ADR surface.
An Agent never rewrites it on its own initiative; a later Decision Record supersedes it through a typed relation.
The Maintainer may amend, merge or remove Decision Records to keep the set concise.

## Dialect

This repo's declared documentation conventions, in [docs/CONVENTIONS.md](docs/CONVENTIONS.md).

## Doctor Check

One named test that `duster doctor` runs against the installation, reported as ok, warn or fail.

## Flat View

The rendering of a Scan that ranks every directory by its own direct contents, regardless of depth.

## Gitignore Mode

The Setting that decides how gitignored paths are treated in a Scan: included, excluded, or the only paths counted.

## Ignored Root

A Scan Root that itself sits inside a gitignored directory, so everything beneath it is ignored.

## Maintainer

The owner of this repo.
Only the Maintainer states a Requirement.

## Preset

A YAML file of Settings saved under a name, applied before the command line's own flags.

## Release Build

A binary built by the release workflow and published on GitHub Releases.
`duster update` replaces it with a newer Release Build.

## Remainder Row

The `... N more` row that closes a level of the Tree View, so the level's rows add up to their parent.

## Requirement

Something the Maintainer has stated the project must do or must never do.

## Scan

One walk of the filesystem from a Scan Root, producing the sizes and file counts of every directory beneath it.

## Scan Root

The directory a Scan starts from.

## Setting

One named option of a Scan.
Its name is the same as a command-line flag, a Preset key and a key of `Options::set`.

## Source Build

A binary built locally with `make build` or `make install`.
It reports itself as such, and updates itself only with `duster update --force`.

## Tree View

The default rendering of a Scan: the largest children of each directory, level by level, down to the chosen depth.
