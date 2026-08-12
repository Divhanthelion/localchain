# llm-flowgraph

Desktop node graph for chaining local LLMs (LM Studio). The Rust package is named `localchain`; workflow files use the `.localchain` extension.

## Requirements

- [Rust](https://rustup.rs/)
- [LM Studio](https://lmstudio.ai) with a model loaded

## Build

```bash
git clone https://github.com/Divhanthelion/llm-flowgraph.git
cd llm-flowgraph
cargo run --release
```

Single-node execution in the GUI is still unfinished. Non-streaming graph runs work.

## License

MIT
