# Ultra-Low-Latency Order Book (Rust)

## Overview
This project implements a **single-threaded, high-performance order book** designed for **HFT-style trading engines**.  
Focus is on **minimal latency**, memory locality, and cache-efficient data structures.  

The engine supports **limit orders** with **price-time priority** (FIFO per price level). Memory allocations are minimized in the hot path for ultra-low-latency performance.

---

## Design Decisions

- **Single-threaded**: No concurrency primitives (`Arc`, `Mutex`, or atomics).  
- **Preallocated arena (SoA)**: Orders stored in separate arrays for IDs, prices, quantities, and side flags to ensure **cache-friendly access**.  
- **Price-time priority**: FIFO implemented using linked indices per price bucket.  
- **Fixed price ladder**: Price buckets allow **O(1) insertion, removal, and lookup**.  
- **Minimal dynamic memory allocation**: Heap allocation occurs only during initialization; the hot path avoids runtime allocation.  
- **Trade logging**: Each executed trade is stored in a `TradeLog` array for audit or analytics.

---

## Data Structures

- **OrderArena**: Holds all orders in separate arrays, maintains a **free list** for fast allocation and deallocation.  
- **PriceBucket**: FIFO list per price, with head/tail indices for **O(1) insertion/removal**.  
- **OrderBook**: Contains the arena, bid/ask ladders, best bid/ask pointers, and a trade log.

---

## Features

- Add **limit orders**  
- **Cancel and update orders** efficiently  
- **Price-time priority matching (FIFO)**  
- **Best bid/ask tracking**  
- **Trade logging** in a preallocated array for zero-cost hot path execution  
- Optimized **hot-path memory access** for ultra-low latency

---

## How It Works

1. **Adding an order**: Allocates a slot in the arena, inserts it into the correct price bucket, updates best bid/ask, and runs the matching loop.  
2. **Matching engine**: Continuously matches the top bid vs the top ask. Supports partial fills and logs trades.  
3. **Cancelling/updating orders**: Uses O(1) lookup via arena indices to remove, update, or move orders across buckets.  
4. **Trade logging**: Captures every executed trade in the preallocated `TradeLog`.

---

## Benchmark

- **Test scenario**: 100,000 orders inserted with varying prices and alternating buy/sell sides.  
- Measured latency using `std::time::Instant`.  
- Verified **matching correctness**, **FIFO behavior**, and **best bid/ask updates**.  
- Sample metrics from `cargo run --release`:

