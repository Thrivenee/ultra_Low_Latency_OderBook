use std::time::Instant;
use crate::orderbook::OrderBook;

pub fn run_benchmark() {
    const N_ORDERS: usize = 100_000;

    // Pre-allocate arrays for tracking orders (hot path is fully stack/arena based)
    let mut order_prices = [0u32; N_ORDERS];
    let mut order_indices = [0i32; N_ORDERS];
    let mut order_is_buy = [false; N_ORDERS];

    let mut ob = OrderBook::new();

    // ------------------------------
    // Benchmark: Add orders
    // ------------------------------
    let start_add = Instant::now();
    for i in 0..N_ORDERS {
        let is_buy = i % 2 == 0;
        let price = if is_buy { 100 + (i % 50) as u32 } else { 150 - (i % 50) as u32 };

        let idx = ob.add_order(i as u64, price, 1, is_buy).unwrap();
        order_prices[i] = price;
        order_indices[i] = idx;
        order_is_buy[i] = is_buy;
    }
    let duration_add = start_add.elapsed();
    println!(
        "Added {} orders in {:.3?} (avg {} ns per add)",
        N_ORDERS,
        duration_add,
        duration_add.as_nanos() / N_ORDERS as u128
    );

    // ------------------------------
    // Benchmark: Cancel 10% of orders
    // ------------------------------
    let start_cancel = Instant::now();
    for i in 0..(N_ORDERS / 10) {
        let _ = ob.cancel_order(order_prices[i], order_indices[i], order_is_buy[i]);
    }
    let duration_cancel = start_cancel.elapsed();
    println!(
        "Canceled {} orders in {:.3?} (avg {} ns per cancel)",
        N_ORDERS / 10,
        duration_cancel,
        duration_cancel.as_nanos() / (N_ORDERS / 10) as u128
    );

    // ------------------------------
    // Benchmark: Update 10% of orders
    // ------------------------------
    let start_update = Instant::now();
    for i in (N_ORDERS / 10)..(2 * N_ORDERS / 10) {
        let new_price = order_prices[i] + 1; // slight price change
        let new_qty = 2;
        ob.update_order(order_indices[i], new_price, new_qty);
    }
    let duration_update = start_update.elapsed();
    println!(
        "Updated {} orders in {:.3?} (avg {} ns per update)",
        N_ORDERS / 10,
        duration_update,
        duration_update.as_nanos() / (N_ORDERS / 10) as u128
    );

    // ------------------------------
    // Snapshot: Top 5 Bids and Asks
    // ------------------------------
    println!("\nTop 5 Bids and Asks after benchmark:");
    ob.print_book(5);

    // ------------------------------
    // Trades executed
    // ------------------------------
    println!("Total trades executed: {}", ob.trades.head);
}
