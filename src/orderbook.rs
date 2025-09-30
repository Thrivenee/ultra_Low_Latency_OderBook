#![allow(dead_code)]
use core::cmp::min;

/// Tunables
pub const MAX_ORDERS: usize = 65_536;
pub const PRICE_MIN: u32 = 0;
pub const PRICE_MAX: u32 = 10_000;
pub const PRICE_RANGE: usize = (PRICE_MAX - PRICE_MIN + 1) as usize;
pub const INVALID: i32 = -1;

/// Trade representation
#[derive(Debug, Clone, Copy)]
pub struct Trade {
    pub buy_id: u64,
    pub sell_id: u64,
    pub price: u32,
    pub qty: u64,
}

/// Pre-allocated trade log
#[repr(align(64))]
pub struct TradeLog {
    pub trades: Box<[Option<Trade>; MAX_ORDERS]>,
    pub head: usize,
}

impl TradeLog {
    pub fn new() -> Self {
        Self {
            trades: Box::new([None; MAX_ORDERS]),
            head: 0,
        }
    }

    #[inline(always)]
    pub fn push(&mut self, trade: Trade) {
        if self.head >= MAX_ORDERS { self.head = 0; } // wrap around safely
        self.trades[self.head] = Some(trade);
        self.head += 1;
    }

    pub fn clear(&mut self) { self.head = 0; }
}

/// OrderArena using SoA (Structure of Arrays)
#[repr(align(64))]
pub struct OrderArena {
    pub id: Box<[u64; MAX_ORDERS]>,
    pub price: Box<[u32; MAX_ORDERS]>,
    pub qty: Box<[u64; MAX_ORDERS]>,
    pub is_buy: Box<[bool; MAX_ORDERS]>,
    pub next: Box<[i32; MAX_ORDERS]>, // next in same price bucket
    pub prev: Box<[i32; MAX_ORDERS]>, // prev in same price bucket
    pub free_next: Box<[i32; MAX_ORDERS]>, // free-list link
    pub free_head: i32,
    pub used: usize,
}

impl OrderArena {
    pub fn new() -> Self {
        let mut arena = Self {
            id: Box::new([0; MAX_ORDERS]),
            price: Box::new([0; MAX_ORDERS]),
            qty: Box::new([0; MAX_ORDERS]),
            is_buy: Box::new([false; MAX_ORDERS]),
            next: Box::new([INVALID; MAX_ORDERS]),
            prev: Box::new([INVALID; MAX_ORDERS]),
            free_next: Box::new([INVALID; MAX_ORDERS]),
            free_head: 0,
            used: 0,
        };
        // initialize free list
        for i in 0..(MAX_ORDERS as i32) {
            arena.free_next[i as usize] = if i == (MAX_ORDERS as i32 - 1) { INVALID } else { i + 1 };
        }
        arena
    }

    #[inline(always)]
    pub fn alloc_index(&mut self) -> Option<i32> {
        if self.free_head == INVALID { return None; }
        let idx = self.free_head;
        self.free_head = self.free_next[idx as usize];
        // reset pointers
        self.next[idx as usize] = INVALID;
        self.prev[idx as usize] = INVALID;
        self.free_next[idx as usize] = INVALID;
        self.used = self.used.saturating_add(1);
        Some(idx)
    }

    #[inline(always)]
    pub fn free_index(&mut self, idx: i32) {
        // push onto free list
        self.free_next[idx as usize] = self.free_head;
        self.free_head = idx;
        // Note: keep used as a rough counter (don't underflow)
        self.used = self.used.saturating_sub(1);
        // clear payload (optional)
        self.id[idx as usize] = 0;
        self.price[idx as usize] = 0;
        self.qty[idx as usize] = 0;
        self.is_buy[idx as usize] = false;
        self.next[idx as usize] = INVALID;
        self.prev[idx as usize] = INVALID;
    }
}

/// Price bucket storing head/tail indices for FIFO
#[repr(align(64))]
#[derive(Copy, Clone)]
pub struct PriceBucket {
    pub head: i32,
    pub tail: i32,
}

impl PriceBucket {
    pub fn new() -> Self { Self { head: INVALID, tail: INVALID } }
    #[inline(always)]
    pub fn is_empty(&self) -> bool { self.head == INVALID }
}

/// Main OrderBook
pub struct OrderBook {
    pub arena: OrderArena,
    pub bids: Box<[PriceBucket; PRICE_RANGE]>,
    pub asks: Box<[PriceBucket; PRICE_RANGE]>,
    pub best_bid: i32,
    pub best_ask: i32,
    pub trades: TradeLog,
}

impl OrderBook {
    pub fn new() -> Self {
        let bids = Box::new(core::array::from_fn(|_| PriceBucket::new()));
        let asks = Box::new(core::array::from_fn(|_| PriceBucket::new()));
        Self {
            arena: OrderArena::new(),
            bids,
            asks,
            best_bid: INVALID,
            best_ask: INVALID,
            trades: TradeLog::new(),
        }
    }

    #[inline(always)]
    fn price_to_idx(price: u32) -> Option<usize> {
        if price < PRICE_MIN || price > PRICE_MAX { None } else { Some((price - PRICE_MIN) as usize) }
    }

    /// Insert index into bucket tail (FIFO)
    fn insert_into_bucket(&mut self, pidx: usize, idx: i32, is_buy: bool) {
        let bucket = if is_buy { &mut self.bids[pidx] } else { &mut self.asks[pidx] };
        if bucket.tail == INVALID {
            bucket.head = idx;
            bucket.tail = idx;
            self.arena.next[idx as usize] = INVALID;
            self.arena.prev[idx as usize] = INVALID;
        } else {
            let tail = bucket.tail as usize;
            self.arena.next[tail] = idx;
            self.arena.prev[idx as usize] = bucket.tail;
            self.arena.next[idx as usize] = INVALID;
            bucket.tail = idx;
        }
    }

    /// Remove index from its bucket (O(1) with prev/next maintained)
    fn remove_from_bucket(&mut self, pidx: usize, idx: i32, is_buy: bool) {
        let bucket = if is_buy { &mut self.bids[pidx] } else { &mut self.asks[pidx] };
        let prev = self.arena.prev[idx as usize];
        let next = self.arena.next[idx as usize];

        if prev != INVALID {
            self.arena.next[prev as usize] = next;
        } else {
            // removing head
            bucket.head = next;
        }

        if next != INVALID {
            self.arena.prev[next as usize] = prev;
        } else {
            // removing tail
            bucket.tail = prev;
        }

        // clear links for idx
        self.arena.next[idx as usize] = INVALID;
        self.arena.prev[idx as usize] = INVALID;
    }

    /// Add limit order
    pub fn add_order(&mut self, id: u64, price: u32, qty: u64, is_buy: bool) -> Result<i32, &'static str> {
        let pidx = Self::price_to_idx(price).ok_or("price out of range")?;
        let idx = self.arena.alloc_index().ok_or("order arena full")?;
        let ui = idx as usize;

        self.arena.id[ui] = id;
        self.arena.price[ui] = price;
        self.arena.qty[ui] = qty;
        self.arena.is_buy[ui] = is_buy;

        self.insert_into_bucket(pidx, idx, is_buy);

        // update best pointers
        if is_buy {
            if self.best_bid == INVALID || (pidx as i32) > self.best_bid {
                self.best_bid = pidx as i32;
            }
        } else {
            if self.best_ask == INVALID || (pidx as i32) < self.best_ask {
                self.best_ask = pidx as i32;
            }
        }

        // match
        self.match_loop();
        Ok(idx)
    }

    /// Cancel order given price (must provide known price), index and side
    pub fn cancel_order(&mut self, price: u32, idx: i32, is_buy: bool) -> bool {
        if idx == INVALID { return false; }
        let pidx = match Self::price_to_idx(price) { Some(x) => x, None => return false };
        // ensure idx actually belongs to this bucket? we assume caller knows price.
        self.remove_from_bucket(pidx, idx, is_buy);
        self.arena.free_index(idx);

        // update bests
        if is_buy { self.update_best_bid(); } else { self.update_best_ask(); }
        true
    }

    /// Update order: if price changed, we move to new bucket; quantity always updated
    pub fn update_order(&mut self, idx: i32, new_price: u32, new_qty: u64) -> bool {
        if idx == INVALID { return false; }
        let ui = idx as usize;
        let old_price = self.arena.price[ui];
        let is_buy = self.arena.is_buy[ui];

        if old_price == new_price {
            // just change qty
            self.arena.qty[ui] = new_qty;
            true
        } else {
            // remove from old bucket (use old price index)
            let old_pidx = match Self::price_to_idx(old_price) { Some(x) => x, None => return false };
            self.remove_from_bucket(old_pidx, idx, is_buy);
            // update fields
            self.arena.price[ui] = new_price;
            self.arena.qty[ui] = new_qty;
            // insert into new bucket
            let new_pidx = match Self::price_to_idx(new_price) { Some(x) => x, None => return false };
            self.insert_into_bucket(new_pidx, idx, is_buy);
            // update bests
            if is_buy {
                if self.best_bid == INVALID || (new_pidx as i32) > self.best_bid { self.best_bid = new_pidx as i32; }
            } else {
                if self.best_ask == INVALID || (new_pidx as i32) < self.best_ask { self.best_ask = new_pidx as i32; }
            }
            true
        }
    }

    /// matching loop: iterative, safe updates of heads/tails
    fn match_loop(&mut self) {
        let mut safety_counter: usize = 0;
        // loop while there's crossing (best_bid price index >= best_ask price index)
        while self.best_bid != INVALID && self.best_ask != INVALID && self.best_bid >= self.best_ask {
            // safety guard
            if safety_counter > MAX_ORDERS { break; }
            safety_counter += 1;

            let bid_p = self.best_bid as usize;
            let ask_p = self.best_ask as usize;

            let bid_idx = self.bids[bid_p].head;
            let ask_idx = self.asks[ask_p].head;

            if bid_idx == INVALID {
                self.update_best_bid(); // advance to next non-empty
                continue;
            }
            if ask_idx == INVALID {
                self.update_best_ask();
                continue;
            }

            let bid_q = self.arena.qty[bid_idx as usize];
            let ask_q = self.arena.qty[ask_idx as usize];
            let trade_qty = min(bid_q, ask_q);
            let trade_price = self.arena.price[ask_idx as usize]; // price at which trade happens (taking ask)

            // push trade
            self.trades.push(Trade {
                buy_id: self.arena.id[bid_idx as usize],
                sell_id: self.arena.id[ask_idx as usize],
                price: trade_price,
                qty: trade_qty,
            });

            // decrement quantities
            self.arena.qty[bid_idx as usize] = bid_q - trade_qty;
            self.arena.qty[ask_idx as usize] = ask_q - trade_qty;

            // if bid fully filled, remove head of bid bucket and free index
            if self.arena.qty[bid_idx as usize] == 0 {
                // remove head (bid_idx should equal bucket.head)
                self.remove_from_bucket(bid_p, bid_idx, true);
                self.arena.free_index(bid_idx);
            }

            // if ask fully filled, remove head of ask bucket and free index
            if self.arena.qty[ask_idx as usize] == 0 {
                self.remove_from_bucket(ask_p, ask_idx, false);
                self.arena.free_index(ask_idx);
            }

            // update best pointers to skip empty buckets
            self.update_best_bid();
            self.update_best_ask();
        }
    }

    #[inline(always)]
    fn update_best_bid(&mut self) {
        // scan downwards from current best_bid if set, else full scan
        if self.best_bid == INVALID {
            for i in (0..PRICE_RANGE).rev() {
                if !self.bids[i].is_empty() { self.best_bid = i as i32; return; }
            }
            self.best_bid = INVALID;
            return;
        }

        // if current best is empty, move down until non-empty or INVALID
        while self.best_bid != INVALID {
            let bi = self.best_bid as usize;
            if !self.bids[bi].is_empty() { return; }
            self.best_bid -= 1;
            if self.best_bid < 0 { self.best_bid = INVALID; return; }
        }
    }

    #[inline(always)]
    fn update_best_ask(&mut self) {
        if self.best_ask == INVALID {
            for i in 0..PRICE_RANGE {
                if !self.asks[i].is_empty() { self.best_ask = i as i32; return; }
            }
            self.best_ask = INVALID;
            return;
        }

        while self.best_ask != INVALID {
            let ai = self.best_ask as usize;
            if !self.asks[ai].is_empty() { return; }
            self.best_ask += 1;
            if (self.best_ask as usize) >= PRICE_RANGE { self.best_ask = INVALID; return; }
        }
    }

    pub fn print_book(&self, limit: usize) {
        println!("=== OrderBook snapshot ===");
        println!("Bids (best first):");
        let mut printed = 0;
        if self.best_bid != INVALID {
            let mut p = self.best_bid as i32;
            while p >= 0 && printed < limit {
                let bucket = &self.bids[p as usize];
                let mut cur = bucket.head;
                while cur != INVALID && printed < limit {
                    let ui = cur as usize;
                    println!("BID id={} price={} qty={}", self.arena.id[ui], self.arena.price[ui], self.arena.qty[ui]);
                    cur = self.arena.next[ui];
                    printed += 1;
                }
                p -= 1;
            }
        }

        println!("Asks (best first):");
        printed = 0;
        if self.best_ask != INVALID {
            let mut p = self.best_ask as i32;
            while (p as usize) < PRICE_RANGE && printed < limit {
                let bucket = &self.asks[p as usize];
                let mut cur = bucket.head;
                while cur != INVALID && printed < limit {
                    let ui = cur as usize;
                    println!("ASK id={} price={} qty={}", self.arena.id[ui], self.arena.price[ui], self.arena.qty[ui]);
                    cur = self.arena.next[ui];
                    printed += 1;
                }
                p += 1;
                if p >= PRICE_RANGE as i32 { break; }
            }
        }
        println!("=== End snapshot ===");
    }
}
