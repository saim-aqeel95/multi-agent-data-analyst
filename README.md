<<<<<<< HEAD
# AI Data Analyst (Rust)

Multi-agent system that answers business questions from a database:
spec refinement → MCQ clarification → SQL generation → safety-guarded execution → insights → PDF report.

## Architecture

```
                  Orchestrator (resumable state machine)
        ┌──────────┬──────────┬─────────┬──────────┬───────────┐
     Spec      Clarifier   SQL        Guard /   Insight
     Refiner   (MCQ)       Generator  Executor  Generator
        └──────────┴──────────┴────┬────┴──────────┴───────────┘
                                   Database (LLM never touches it directly)
```

All SQL passes `db::safety::validate` before execution:
exactly one statement, SELECT/CTE only (AST-verified with `sqlparser`),
forbidden-keyword blocklist, `query_only` SQLite pragma, and a driver-level row cap.

## Layout

| File | Role |
|---|---|
| `src/llm/mod.rs` | `Llm` trait + `OpenAiClient` (OpenAI-compatible API) + offline `MockLlm` |
| `src/agents/mod.rs` | The five agents as thin, testable functions with scoped system prompts |
| `src/db/mod.rs` | `Database` trait + SQLite impl, schema context injection |
| `src/db/safety.rs` | SQL safety validation (unit-tested) |
| `src/orchestrator.rs` | Central orchestrator: `FlowState` machine, human-in-the-loop `resume()` |
| `src/report/mod.rs` | Dependency-free PDF writer (text/tables; add charts via `printpdf`+`plotters`) |

## Run

```bash
cargo run           # offline demo: MockLlm + seeded SQLite, writes sample_report.pdf
cargo test          # SQL safety tests
```

## Use a real model

In `main.rs`, replace `MockLlm` with:

```rust
let llm = llm::OpenAiClient::new(
    "https://api.openai.com/v1",        // or http://localhost:11434/v1 (Ollama)
    &std::env::var("OPENAI_API_KEY")?,
    "gpt-4o-mini",
);
```

## Wiring it to a web service

`FlowState` is `Serialize`/`Deserialize`: persist it when `StepOutput::Questions`
is returned, render the MCQs, and call `orchestrator.resume(state, answers)`
on the user's next request — that is the whole human-in-the-loop contract.
=======
# ai-data-analyst
>>>>>>> 1a351e999529f2d76bc949d896bbb156269a318c
