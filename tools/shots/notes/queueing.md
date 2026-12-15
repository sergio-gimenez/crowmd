# Queueing at the edge

A request that reaches an edge node waits behind every request that got there first. With arrivals at rate $\lambda$ and service at rate $\mu$, the node is busy a fraction $\rho = \lambda / \mu$ of the time.

## Time in the system

For an M/M/1 queue, the mean time a request spends waiting and being served is

$$
W = \frac{1}{\mu - \lambda} = \frac{1}{\mu\,(1 - \rho)}
$$

so latency doubles between 50% and 75% load, and doubles again by 87.5%.

> [!NOTE]
> Keep the node below $\rho \approx 0.7$ and the tail stays predictable.

## Where the time goes

```mermaid
flowchart LR
    UE([Phone]) -->|radio| RAN[Cell]
    RAN --> UPF{{Edge UPF}}
    UPF -->|local| App[(Edge app)]
    UPF -.->|fallback| Cloud[(Region)]
```

## Measuring it

```python
def mean_time(lam: float, mu: float) -> float:
    """Seconds a request spends in an M/M/1 queue."""
    assert lam < mu, "the queue never drains"
    return 1 / (mu - lam)
```

| Load $\rho$ | Mean time at $\mu$ = 1000/s |
| ----------- | --------------------------- |
| 0.50        | 2 ms                        |
| 0.75        | 4 ms                        |
| 0.90        | 10 ms                       |

- [x] Measure the service rate
- [x] Plot latency against load
- [ ] Alert above 70% load
