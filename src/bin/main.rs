use std::time::Instant;
use low_latency_orderbook::orderbook::OrderBook;

fn main() {
    let n_orders = 100_000;
    let mut ob = OrderBook::new();

    let start = Instant::now();

    for i in 0..n_orders {
        let id = i as u64 + 1;
        let price = ((i * 7) % 1000 + 1) as u32; // spread prices across 1..1000
        let qty = ((i % 5) + 1) as u64;         // quantity 1..5
        let is_buy = i % 2 == 0;

        // Use correct add_order signature
        ob.add_order(id, price, qty, is_buy).unwrap();
    }

    let duration = start.elapsed();
    println!("Processed {} orders in {:?}", n_orders, duration);

    // Print top 5 bids and asks
    println!("Top 5 Bids and Asks:");
    ob.print_book(5);
}