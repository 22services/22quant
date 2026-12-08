# Standing instructions (from the owner, 2026-12-08)

## Goal
Build **several strategies that, traded together, make the owner profitable on a prop firm**
(Lucid / Topstep-style futures evaluation and funded accounts). "Profitable" means a positive
expected value after evaluation fees: expected payouts > expected fees, measured on real data under
the firm's actual rules (profit target, trailing drawdown, daily loss limit, consistency, flat
times, contract limits).

## How to work
* **Do not stop and do not ask** whether to continue, or for data. Keep iterating until the goal is
  met or no documented source remains to test with reachable data.
* **Method: 5 whys.** After every iteration, run a 5-whys on the shortfall; its root cause decides
  the next iteration. Record each in `q22/research/PREREGISTRATION.md` (addendum written *before*
  the result is computed, result + 5 whys after).
* **Data:** the owner authorises fetching any public data needed (VIX family, futures, rates,
  ETFs, calendars, …). Do not suggest "if you can add a data source" — go and get it.
* **No hallucination.** Report measured numbers only, with the costs and the caveats; cite sources
  for every documented effect.

## Constraints
* Delivered system is Rust (`q22/`). Python only for one-off analysis, run with `-I`.
* Develop on the session branch given by the harness; commit and push there; no PR unless asked.
* Git author: `-c user.name=bilal -c user.email=<owner email from context>`; never send it outside.
* Secrets only from environment variables.
