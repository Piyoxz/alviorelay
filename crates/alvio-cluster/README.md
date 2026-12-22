# alvio-cluster

> **Deterministic multi-node room placement, heartbeats, and graceful node draining for AlvioRelay.**

[![crates.io](https://img.shields.io/crates/v/alvio-cluster.svg)](https://crates.io/crates/alvio-cluster)
[![docs.rs](https://docs.rs/alvio-cluster/badge.svg)](https://docs.rs/alvio-cluster)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT)

> **Where This Crate Fits:** Multi-node coordination primitives (FNV-1a consistent hashing + drain mode). Pair with `alvio-sfu::RoomPipe` for cross-node RTP cascading. For the runnable server, use **[`alvio-relay`](https://crates.io/crates/alvio-relay)**. See **[Crates Guide](https://github.com/Piyoxz/alviorelay/blob/main/docs/CRATES_GUIDE.md)**.

## Features

- Deterministic FNV-1a 64-bit `ConsistentHashPlacement` with `node_id` tie-breaking.
- `LeastLoadedPlacement` strategy.
- Atomic `ClusterRegistry` with 60s heartbeat staleness eviction.
- `DrainController` for zero-downtime maintenance.

## Installation

```toml
[dependencies]
alvio-cluster = "0.4.0"
```

## Quick Example

```rust
use alvio_cluster::{ClusterNode, ClusterRegistry, ConsistentHashPlacement, PlacementStrategy};

let registry = ClusterRegistry::new();
registry.register(ClusterNode::new("sg-1", "10.0.0.1:7880", "10.0.0.1:7882"));
let placement = ConsistentHashPlacement::new();
let _node = placement.select_node("room-global", &registry.healthy_nodes());
```

## License

Dual-licensed under [Apache-2.0](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-APACHE) or [MIT](https://github.com/Piyoxz/alviorelay/blob/main/LICENSE-MIT).
