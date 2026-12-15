# andomi-api

Single source of the `andomi.job/1` and `andomi.worker/1` contracts (docs/architecture.md §5),
the output naming rules (`naming`) and the page range parser (`page_range`).

## Generated files

| File | Content |
|---|---|
| `apps/desktop/src/generated/andomi-api.ts` | TypeScript types, `CommandMap`, `EventMap` |
| `crates/andomi-api/schema/andomi-api.schema.json` | JSON Schema 2020-12, one entry per type under `$defs` |

Do not edit them. After changing a type, run this from the repository root and commit the result:

```
cargo run -p andomi-api --features codegen --bin andomi-api-codegen
```

With `-- --check` the command writes nothing and fails if a file is out of date. CI runs that.

## Changing a type

1. Change the Rust type. A new type also goes into the list in `src/codegen.rs`.
2. Update or add `tests/golden/<Type>.json` (an array of examples) and list it in `tests/golden.rs`.
3. Regenerate.

Once the API has consumers, changing an existing golden example is a breaking change and needs `andomi.job/2`
(§5.1). Adding an optional field is not.

Tests: `cargo test -p andomi-api --features codegen`
