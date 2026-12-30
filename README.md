# smithplates-cli

Define nested commands in Smithy. The Rust library validates a Smithy 2.0 JSON
projection and returns typed command metadata. A provider such as
`smithplates-cli-rust` can use that metadata to generate a parser and handlers.
Planning performs no I/O and executes no operations.

## Try the examples

With Rust 1.101.0, run the metadata inspector from this checkout. It reads a
settings file and a projection on stdin. The checked-in projections let you
run these commands without a Smithy installation.

```sh
cargo run --locked --example inspect -- examples/settings.json < examples/tools.json
cargo run --locked --example inspect -- examples/derive.json < examples/tools.json
cargo run --locked --example inspect -- examples/sqlite/settings.json < examples/sqlite/store.json
```

| Settings | Service | Command paths |
| --- | --- | --- |
| [Explicit](examples/settings.json) | `demo#Tools` | `items get`, `items put` |
| [HTTP](examples/derive.json) | `demo#Tools` | `http read-item`, `items get`, `items put` |
| [SQLite](examples/sqlite/settings.json) | `demo.store#Catalog` | `store find` |

See the [combined metadata snapshot](tests/snapshots/tools.json) for the
complete inputs, outputs and bindings.

## Declare a command

Import [models/smithplates.cli.smithy](models/smithplates.cli.smithy) when
assembling the service. This file is the standalone model asset. Verify its
bytes against a trusted checkout with `sha256sum -c SHA256SUMS`.

```smithy
use smithplates.cli#arg
use smithplates.cli#command
use smithplates.cli#flag
use smithplates.cli#option

@command(path: ["items", "put"])
operation PutItem {
    input := {
        @required
        @arg(position: 1)
        key: String

        @option(long: "detail", short: "d", encoding: "json")
        detail: Document

        @option(long: "payload", encoding: "base64")
        payload: Blob

        @option(long: "tag", short: "t")
        tags: Tags

        @flag(short: "n")
        dryRun: Boolean
    }
    output := {
        @required
        accepted: Boolean
    }
}

list Tags {
    member: String
}
```

The [full model](examples/tools.smithy) also declares `items get` with a
required key and an optional revision. Example arguments for a generated CLI:

```sh
tools items put A1 -d '{"color":"blue"}' --payload SGVsbG8= -t sale -t new --dry-run
tools items get A1 3
```

### Paths and arguments

Use at most one binding per input member.

| Binding | Example | Meaning |
| --- | --- | --- |
| `@arg(position: 1)` | `A1` | Positional value. `position` is required. |
| `@option(long: "tag", short: "t")` | `-t sale` or `--tag sale` | Named argument. Each occurrence takes a value. |
| `@option` on `enabled: Boolean` | `--enabled false` | The Boolean value must be explicit. |
| `@flag(short: "n")` on `dryRun` | `-n` or `--dry-run` | Scalar Boolean switch. `encoding` is forbidden. |

- Without a binding, scalar Booleans (including aliases) become flags. All
  other members become options, including lists of Booleans.
- Options and flags default to the member name in kebab case. Use `long`
  to override it and `short` to add an alias. Long and short names must be
  unique across options and flags within a command.
- Positions start at 1 without gaps. Required positions precede optional
  ones. Only the last position may repeat.
- `@required` determines presence on both input and output. Other members
  are optional, including booleans. Lists take one element per option
  occurrence or trailing positional value.
- Each path contains one or more words. Its final word is the verb. Paths
  can share groups. A path cannot duplicate another path or be its prefix.
- Path words and long names use ASCII kebab case, starting with a lowercase
  letter. Omit leading dashes. Short names are single ASCII letters. Reserve
  the `help` command word and `--help`, `--version`, `-h`, `-V` for clap.

**Migrating named `@arg` bindings:** Keep `@arg(position: N)` for positional
values. Replace `@arg(short: "t")` with `@option(short: "t")` for named
values. For a Boolean switch, use `@flag` and remove any `encoding`.
Update the Smithy imports and rebuild the projection. The planner rejects
`@arg` with `long`, `short` or a missing `position`.

### Types

Input and output must be structures, `smithy.api#Unit`, or omitted. Unit
and omitted shapes have no fields. Members support the types below, named
aliases and one level of non-sparse lists. Encoding defaults to the listed
value. An explicit `encoding` on `@arg` or `@option` must agree with the
element type.
In the JSON projection, `smithy.api#String` is a member `target`. A named
string alias must declare `"type": "string"`.

| Smithy type | Argument encoding |
| --- | --- |
| `String`, `Boolean`, `Byte`, `Short`, `Integer`, `Long`, `Float`, `Double` | `text` |
| `Document` | `json` |
| `Blob` | `base64` |

The planner rejects nested structures, nested lists, maps, unions, enums,
timestamps, arbitrary-precision numbers, streams, `@default` and
`@clientOptional`. Flatten mixins before planning. Providers handle
runtime parsing and any further transport or language restrictions.

Planning also rejects `@range`, `@length`, `@pattern`, `@uniqueItems` and
`@sensitive` on selected operations and their input and output data. This
includes structures, members, aliases, lists, list elements and SQLite table
keys. Generated bindings do not enforce these constraints or redact values
in `Debug` output. Unselected operations and unrelated shapes
can still use these traits.

## Select operations

Pass `{"service":"demo#Tools"}` to include only operations with `@command`
in that service, including its resources. HTTP traits alone expose nothing.
Add `derive` entries for individual operations without `@command`:

```json
{
  "service": "demo#Tools",
  "derive": [
    {"operation": "demo#ReadItem", "kind": "http", "path": ["items", "read"]}
  ]
}
```

Omit `path` for `[kind, kebab-case operation name]`, here `http read-item`.
Derived inputs follow the same binding rules. Each operation can be selected
once. Unknown settings, an empty selection, an operation outside the service
or a conflict with an explicit command fail planning.

- **HTTP:** select an `@http` GET operation with an absolute URI path. Its
  declared input and output supply the fields. `DeleteItem` stays excluded.
- **SQLite:** the [store model](examples/sqlite/store.smithy) uses the
  Smithplates SQL traits. Select `@sqlDeriveSelectOne` without joins, with
  `DerivedStruct` input and its target `@sqlTable` as output. Every
  `@sqlPrimaryKey` becomes a required input with its Smithy member name.
  A keyless table fails. Output includes all columns with their original
  requiredness. The example binds `ownerId` at position 1 and `itemId` to
  `--item-id` (alias `-i`). Only the read is selected.

## Rust API

```rust
let commands = smithplates_cli::plan(&projection, &settings)?;
```

Both arguments are `serde_json::Value`. The result is `Result<Plan, String>`.
`Plan` implements `serde::Serialize`. Match `Binding::Positional` for positional
values, `Binding::Option` for named values and `Binding::Flag` for Boolean
switches. Providers that handled all named inputs as `Flag` must handle
`Option` separately.

Commands sort by path. Inputs list positions by index, then options and flags
together by long name. Outputs sort by original member name. Field names
retain their Smithy spelling. Collisions after snake-case conversion, or
UpperCamelCase conversion for operations, fail with the conflicting names.

## Verify

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

To verify the model asset with the Smithy CLI (tested with 1.71.0):

```sh
smithy build
cargo run --locked --example inspect -- examples/derive.json \
  < target/smithy/source/model/model.json > target/commands.json
diff -u tests/snapshots/tools.json target/commands.json
```

To refresh the tools projection:

```sh
smithy ast --no-config --flatten models/smithplates.cli.smithy examples/tools.smithy \
  > examples/tools.json
```

For SQLite, set `SQL_MODELS` to the directory containing the two Smithplates
SQL model assets. The example projection keeps the service shapes and the
input sentinel. Rebuild it with the Smithy CLI and `jq`:

```sh
smithy ast --no-config --flatten models/smithplates.cli.smithy \
  "$SQL_MODELS/smithplates.codegen.sql.smithy" \
  "$SQL_MODELS/smithplates.codegen.sql.service.smithy" examples/sqlite/store.smithy |
  jq '.shapes |= with_entries(select(.key | startswith("demo.store#") or . == "smithplates.codegen.sql#DerivedStruct"))' \
  > examples/sqlite/store.json
```

## Registry release

On PRs and manual runs, [Release](.github/workflows/release.yml) checks
`rusty-smithy.json` against the Cargo version, the empty dependency list
and the original `smithplates.cli.smithy` bytes and SHA-256.
Before tagging `Smithplates/smithplates-cli-rust:v0.1.0`, confirm that
`Smithplates/smithplates-cli:v0.1.0` and `Smithplates/Smithplates:rust-v0.1.0`
are selectable (`active` or `deprecated`) on the registry's `main` branch.
[Smithplates #243](https://github.com/Smithplates/Smithplates/issues/243)
still requires verification of the public IDL asset.

1. Keep `SMITHPLATES_RELEASES_ENABLED` unset until registry activation,
   immutable releases and protected `v*` tags are in place. Restrict both
   environments to those tags and require independent approval. Store
   `REGISTRY_ISSUE_TOKEN` only in `registry-request`, scoped to Issues write
   access on the registry alone.
2. With rollout approval, set the repository variable to `true`. Before tagging,
   verify the reviewed commit is in the first-parent history of `main`
   (`git fetch origin main` then `git log --first-parent FETCH_HEAD`).
   Create a protected `vX.Y.Z` tag matching `Cargo.toml` at that commit. Approve
   `plugin-release`, then `registry-request` to submit for catalog review.
   Only the first attempt can publish or submit.
3. On failure, inspect the release and uploads. Search open and closed requests.
   [Submit manually](https://github.com/Smithplates/rusty-smithy-plugin-registry/blob/main/docs/publisher.md)
   only for a verified release with no request. Never move tags or replace
   assets. Use a new version for changed bytes.
