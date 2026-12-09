# ADR 0013: Natural-language search translates with rules first, the model second

- Status: Accepted (amends the validation section of ADR 0011)
- Date: 2026-12-08
- Deciders: AhmedIrfan7

## Context

ADR 0011 shipped "Ask in plain English" as: send the request to a local chat model, parse its answer with the real filter-DSL parser, and fall back to searching the raw request as free text if anything about the answer is invalid. It also recorded, honestly, that small local models do not always pick the ideal filter.

Running the shipped feature on a real machine against the two models it is meant for (`llama3.2` 3B and `llama3.2:1b`, temperature 0) showed the failure was not occasional imprecision but the common case, on the exact example the UI's own placeholder suggests:

| Request                          | Model answer                                                  | v1.0.0 result                                                                                                                   |
| -------------------------------- | ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------- |
| "large pdf files from last year" | `type:pdf size>1y in:"last year"` (3B)                        | `size>1y` is invalid, so the **whole** answer was rejected; the fallback searched for all six words literally and found nothing |
| "old installers"                 | `type:exe size>1gb` (3B)                                      | valid, so accepted, but the invented size filter hides nearly every installer                                                   |
| "videos bigger than 1gb"         | `type:video size>1000kb` (1B)                                 | `type:video` is a category, never an extension, so rejected; fallback found nothing                                             |
| "the invoice from amazon"        | `type:pdf in:"invoice" any other words "from last week"` (1B) | leaked prompt text accepted as search words                                                                                     |

Three separate problems: one bad token discarded an otherwise useful answer; the grammar had no way to say "all videos", so the model's most natural answer could never work; and nothing stopped the model from inventing search words. Underneath them sits a fourth: for well-structured requests (a size, an age, a type) a model is the slow, nondeterministic way to get an answer a small parser gets right every time. Each call also cost 2 to 9 seconds.

## Decision

1. **Rules first.** `atlas_ai::query_rules` is a small deterministic translator for the phrasings people actually use: sizes ("bigger than 1gb", "over 100 megabytes", "large", "huge"), ages ("from last year", "older than 6 months", "in the last 3 days", "old", "recent", with negation: "haven't opened in a year" means older), file types ("pdfs", "spreadsheets"), categories ("videos", "photos", "installers") and well-known folders ("in downloads", "from my desktop"). If it recognizes at least one filter, its answer is used and the model is not called. It is instant and gives the same answer every time.
2. **The model for the long tail**, with **per-token repair** instead of all-or-nothing validation: each token of the model's answer is checked on its own. Tokens that fail to parse (`size>1y`), filters that can never match (`type:` left empty, `in:*folders*`, `in:"last` from a split phrase), and stray quote fragments are dropped; the rest is kept. `type:<category>` (`type:video`) is rewritten to the new `kind:` filter, which is what it means.
3. **Free text must be grounded.** The model may choose filters, but a free-text word survives only if the user actually typed it (allowing simple inflection, "invoice" for "invoices"). This removes leaked prompt text and invented words whatever their length; the old 10-word cap remains as a second line.
4. **A `kind:<category>` filter in the DSL** (`kind:video`, `kind:images`), matching the classifier's category column. `type:` stays "exact extension". This is a grammar addition the parser validates like any other filter (unknown kinds are a parse error, not a silent never-match).
5. **Transparency is kept.** Every result says which translator produced it ("by built-in rules" or "by llama3.2:latest"), next to the translated query, exactly as before. If the cloud path was confirmed but the rules answered, the UI says nothing was sent.

The safety property from ADR 0011 is unchanged: every path, rules or model, ends as a DSL string that has to survive `atlas_search::parser::parse`. No translator ever produces SQL.

## Consequences

Positive:

- The common requests work, instantly and deterministically; the placeholder's own example now translates to `type:pdf size>10mb age<1y`.
- A mostly-right model answer is used rather than thrown away for one bad token.
- Leaked or invented search words cannot narrow results to nothing.
- The local model is still used for phrasing the rules do not cover, and remains the extension point for richer translation.

Negative / accepted limitations:

- The rules are English-only and cover a fixed vocabulary. A request outside it goes to the model (or falls back) exactly as before.
- "Large" is a fixed threshold (10 MB, 1 GB for "huge"), not relative to the file type. Like ADR 0008's fixed presets, it is a deliberate simplification the translated query makes visible.
- Rules answer before a confirmed cloud request is sent, so a user who enabled cloud AI for a common phrasing gets the local answer. This only ever sends less data, never more.

## Related work

- `crates/atlas-ai/src/query_rules.rs` (rules and their tests), `crates/atlas-ai/src/query_translation.rs` (`translate`, `translate_with_model`, `repair`)
- `crates/atlas-search/src/parser.rs` / `planner.rs` (`kind:`)
- `apps/desktop/src/components/AiSearchView.tsx` ("by ..." attribution)
- ADR 0005 (the DSL this extends), ADR 0011 (the model path this amends)
