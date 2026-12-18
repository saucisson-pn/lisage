# Superseded campaigns

## cmp-1 — SUPERSEDED by cmp-2 (fair campaign)

Bias note: the lisage lanes of cmp-1 ran on order-experiment-prepared
model files (target/order-exp variants) while every witness read the raw
PNML, so on order-sensitive models (peterson-2: 1 358 ms vs 250 s at
identical node counts) the comparison was confounded. Secondary
asymmetries: 3 repetitions for witnesses vs more for lisage, the 1 GiB
cap on witnesses only. See bench/results/cmp-2/ for the fair campaign
(shared prepared orders from bench/orders/, uniform 5 reps, 1 GiB cap on
all lanes, oracle gates, witness validated against pnmc in
cmp-2-calibration.md).
