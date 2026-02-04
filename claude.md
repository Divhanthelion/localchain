# LocalChain - Rust Sequential Model Orchestrator

## Project Overview

A Rust-based GUI application for sequential LLM orchestration using LM Studio as the inference backend. Enables chaining multiple specialized models within VRAM constraints by loading/unloading models dynamically.

## Architecture

```
┌─────────────────────────────────────────────────────────────┐
│                     GUI Layer (egui)                        │
│  ┌─────────────┐  ┌─────────────┐  ┌─────────────┐         │
│  │ InputSource │──│ ModelStep   │──│ Modulator   │──► Out  │
│  └─────────────┘  └─────────────┘  └─────────────┘         │
└─────────────────────────────────────────────────────────────┘
                            │
                            ▼
┌─────────────────────────────────────────────────────────────┐
│                  Orchestration Engine                       │
│  • Actor-based executor (MPSC channels)                     │
│  • Sequential load/unload with keep-alive                   │
│  • Graph traversal and execution                            │
└─────────────────────────────────────────────────────────────┘
                     │                    │
                     ▼                    ▼
┌──────────────────────────┐  ┌──────────────────────────────┐
│   Infrastructure Layer   │  │      Cognitive Layer         │
│  • lms CLI (load/unload) │  │  • HTTP API (localhost:1234) │
│  • State polling (ps)    │  │  • SSE streaming             │
│  • Zombie cleanup        │  │  • Structured output         │
└──────────────────────────┘  └──────────────────────────────┘
```

## Implementation Plan

### Phase 1: Project Foundation ✅
- [x] Initialize Cargo project with workspace structure
- [x] Set up dependencies (tokio, egui, eframe, egui_node_graph2, minijinja, reqwest, serde)
- [x] Create module structure

### Phase 4: GUI Layer (Node Graph) ✅
- [x] Implement egui_node_graph2 traits (DataTypeTrait, NodeDataTrait, NodeTemplateTrait, WidgetValueTrait)
- [x] Create NodeTemplateIter for node finder
- [x] Implement CategoryTrait for node categories
- [x] Integrate node graph editor into App
- [x] Properties panel for selected node editing
- [x] Visual node graph with drag-and-drop connections

### Phase 2: Infrastructure Layer (LM Studio Integration) ✅
- [x] `infrastructure/lms_cli.rs` - Async wrappers for CLI commands
  - [x] `load_model(path, identifier, gpu, context_length)`
  - [x] `unload_model(identifier)`
  - [x] `unload_all()`
  - [x] `list_loaded() -> Vec<LoadedModel>`
  - [x] `list_available() -> Vec<AvailableModel>`
- [x] State polling loop (`wait_for_model_ready`) to verify model readiness
- [x] Zombie process cleanup via `kill_on_drop(true)`
- [x] Startup cleanup with `lms unload --all` in App::Drop

### Phase 3: Cognitive Layer (HTTP Client) ✅
- [x] `cognitive/client.rs` - OpenAI-compatible API client
  - [x] `ChatCompletionRequest` / `ChatCompletionResponse` types
  - [x] `complete(messages, model, params) -> Result<String>`
  - [x] `complete_stream(messages, model, params) -> Receiver<StreamEvent>`
- [x] SSE streaming support for real-time token output
- [x] JSON Schema structured output via `response_format`
- [x] Error handling for connection refused, timeouts

### Phase 5: Modulation Layer ✅
- [x] `modulation/templating.rs` - MiniJinja integration
  - [x] Template rendering with `{{ input }}` variable
  - [x] Custom filters (upper, lower, trim, first_line, word_count, char_count)
- [x] `modulation/transform.rs` - Output transformations
  - [x] Code block extraction (regex)
  - [x] Whitespace normalization
  - [x] JSON extraction
- [x] `modulation/schema.rs` - Structured output
  - [x] JSON Schema validation (`validate_json`)
  - [x] Schema-to-API-format conversion (`schema_to_response_format`)

### Phase 6: Orchestration Engine ✅
- [x] `orchestration/executor.rs` - Actor-based execution
  - [x] Command enum: `RunChain`, `Abort`
  - [x] Event enum: `StepStarted`, `Token`, `StepComplete`, `ChainComplete`, `Error`, `ModelLoading`, `ModelLoaded`
  - [x] MPSC channel communication with GUI
- [x] Graph traversal (topological sort in app.rs)
- [x] Result caching per node (node_outputs HashMap)
- [x] Keep-alive optimization (skip reload if same model via `ensure_model_loaded`)
- [x] Cancellation support with abort flag + kill_on_drop

### Phase 7: Polish & Testing ✅
- [x] Serialization (save/load workflows) - `.localchain` files with full graph state
- [x] Configuration file support - `localchain.toml` with retry settings
- [x] Error recovery and retry logic - Exponential backoff for model loading
- [x] Unit tests for each module - 165 tests covering all modules
- [x] Integration tests with mock LM Studio - 41 tests with wiremock/mock CLI

## Module Structure

```
src/
├── main.rs                 # Entry point, eframe setup
├── lib.rs                  # Library exports
├── infrastructure/
│   ├── mod.rs
│   ├── lms_cli.rs          # lms command wrappers
│   └── server.rs           # Server status management
├── cognitive/
│   ├── mod.rs
│   ├── client.rs           # HTTP client
│   ├── streaming.rs        # SSE handling
│   └── types.rs            # API types
├── gui/
│   ├── mod.rs
│   ├── app.rs              # Main application state
│   ├── nodes.rs            # Node definitions
│   ├── graph.rs            # Node graph integration
│   ├── graph_traits.rs     # egui_node_graph2 traits
│   └── serialization.rs    # Save/load workflows
├── modulation/
│   ├── mod.rs
│   ├── templating.rs       # MiniJinja
│   ├── transform.rs        # Regex/middleware
│   └── schema.rs           # JSON Schema
├── orchestration/
│   ├── mod.rs
│   ├── executor.rs         # Actor executor with retry logic
│   └── state.rs            # Chain state
└── utils/
    ├── mod.rs
    ├── error.rs            # Error types
    └── config.rs           # Configuration + RetryConfig

tests/
├── common/
│   ├── mod.rs              # Test utilities
│   ├── mock_server.rs      # Wiremock HTTP mock
│   ├── mock_cli.rs         # Mock CLI trait
│   └── test_executor.rs    # Testable executor
├── cli_mock_test.rs        # CLI mocking tests
├── client_integration_test.rs  # HTTP client tests
├── executor_integration_test.rs # Executor tests
└── end_to_end_test.rs      # Full workflow tests
```

## Key Dependencies

| Crate | Purpose |
|-------|---------|
| `tokio` | Async runtime (multi-threaded) |
| `eframe` | Native GUI framework |
| `egui` | Immediate-mode UI |
| `egui_node_graph2` | Node graph editor |
| `reqwest` | HTTP client with streaming |
| `minijinja` | Prompt templating |
| `serde` + `serde_json` | Serialization |
| `anyhow` | Error handling |
| `tracing` | Logging |
| `rfd` | Native file dialogs (save/load) |
| `wiremock` | HTTP mocking for tests |
| `chrono` | Date/time utilities |

## CLI Command Reference

| Action | Command | Notes |
|--------|---------|-------|
| Load model | `lms load <path> --identifier <id> --gpu=max` | Use consistent identifier |
| Unload model | `lms unload <id>` | Or `--all` for cleanup |
| List loaded | `lms ps --json` | Poll for readiness |
| List available | `lms ls --json` | Populate model selector |

## API Endpoints

- Base URL: `http://localhost:1234/v1`
- Chat completions: `POST /v1/chat/completions`
- Models list: `GET /v1/models`
- Streaming: Set `"stream": true` in request body

## Performance Notes

- NVMe storage recommended (1-3s model load vs 20s+ for SATA)
- OS page cache helps with repeated model loads
- Keep-alive logic prevents redundant load/unload cycles
- Context window size affects VRAM usage significantly

## Phase 7 Features

### Save/Load Workflows
- **File Format**: `.localchain` (JSON-based, versioned)
- **Keyboard Shortcuts**: 
  - `Cmd/Ctrl+N` - New workflow
  - `Cmd/Ctrl+O` - Open workflow
  - `Cmd/Ctrl+S` - Save workflow
- **Preserves**: Node graph, positions, connections, and all node data

### Configuration File (`localchain.toml`)
```toml
server_port = 1234
default_context_length = 4096
model_load_timeout_ms = 60000
poll_interval_ms = 500

[default_gpu]
type = "max"

[retry]
max_retries = 3
base_delay_ms = 1000
max_delay_ms = 30000
backoff_multiplier = 2.0
```

### Error Recovery & Retry
- Exponential backoff for model loading operations
- Configurable retry settings via config file
- UI feedback during retry attempts
- `ExecutorEvent::RetryAttempt` for visibility into retries

### Test Suite
- **Unit Tests**: 165 tests covering modulation, graph, config, executor modules
- **Integration Tests**: 41 tests using wiremock (HTTP) and mock CLI
- **Test Files**:
  - `cargo test` - Run all tests
  - `cargo test --test integration_test` - Run integration tests only

### Test Structure
```
tests/
├── common/
│   ├── mod.rs              # Shared utilities
│   ├── mock_server.rs      # Wiremock HTTP mock
│   ├── mock_cli.rs         # Mock CLI trait
│   └── test_executor.rs    # Testable executor
├── cli_mock_test.rs        # CLI mocking tests
├── client_integration_test.rs  # HTTP client tests
├── executor_integration_test.rs # Executor tests
└── end_to_end_test.rs      # Full workflow tests
```
