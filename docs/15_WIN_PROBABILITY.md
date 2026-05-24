# 15 · Win Probability — Honest Assessment

The most important doc in the package. If the prize isn't worth the time, the right answer is to walk away. Let's price this honestly.

## The headline number

**~45% probability of winning** for a careful solo dev who starts within the next 3 days and follows the plan in [14_SPRINT_PLAN.md](14_SPRINT_PLAN.md).

## How we get to that number

Decompose:

| Factor | P(success) | Reasoning |
|---|---|---|
| P(we ship before another submission) | 0.55 | Repo is active; #442/#443 builders may pivot to LP-0012. Mitigated by speed. |
| P(implementation works correctly) | 0.85 | Design is conservative; panic-hook is the only real unknown |
| P(reviewer accepts our framing) | 0.95 | Spec explicitly invites design choices; we document trade-offs |
| P(no regressions during eval) | 0.95 | We test extensively + use real RISC0 |

Joint: 0.55 × 0.85 × 0.95 × 0.95 ≈ **0.42** → round to ~45% accounting for the buffer day and quality margin.

## The bull case (60-65%)

- We start in the next 24 hours
- The panic-hook prototype works on Day 1 first try
- We finish by Day 8 leaving Day 9-10 for polish
- No other submission lands first
- Reviewer praises the careful design

This case is plausible but optimistic.

## The bear case (25-30%)

- Another builder publishes before us
- Panic-hook design has subtleties that force a redesign (Approach A fallback)
- Privacy circuit demands more integration than estimated
- A reviewer pushes back on the wire format (forcing 1-2 rev iterations)

## The expected dollar value

```
EV = P(win) × $1,200 = 0.45 × $1,200 = $540
```

At ~80 hours of work (10 days × 8 hours), **effective rate = $6.75/hr** if this is the only outcome we value.

That's bad. **Unless** we capture other value beyond the prize:

1. **Knowledge of LEZ + RISC0 internals** — directly applicable to future LP prizes. There are 15+ prizes in the LP series. Compounds.
2. **Established credibility with maintainers** — even a losing-but-quality submission earns rapport that helps future PRs land
3. **Reusable wire-format design** — the encoder/decoder framework transfers to other zkVM event systems (Polygon Miden, SP1, etc.)
4. **Reference implementation for $20K+/mo monetization play** — a clean events-SDK could be the foundation for a hosted indexer / dev-tools product targeting other zkVM chains

Adjusting EV with reasonable values for these:

| Outcome | Probability | Value |
|---|---|---|
| Win prize ($1,200) | 0.45 | $1,200 |
| Lose prize, gain credibility + skills | 0.50 | ~$2,000 (option value) |
| Lose prize, get nothing useful | 0.05 | $0 |

EV ≈ 0.45 × $1,200 + 0.50 × $2,000 + 0.05 × $0 = **$1,540**

At 80 hours: **$19.25/hr effective**. Still under your target $20K/mo rate (~$120/hr), but the option value is real.

## When this becomes a "no"

The prize is **not** worth pursuing if:

- You don't start within 5 days of today (P(beat competition) drops below 0.30)
- You're not already comfortable with Rust + zkVM concepts (learning curve eats the budget)
- You can't commit 80 hours over the next 2 weeks (slipping past day 14 = competition wins)
- You're not willing to record a 12-minute video with your own voice

## Comparison to other LP prizes you could chase

From the [Logos Builders Hub](https://build.logos.co/prize), there are likely ~10-20 open LP prizes. Without seeing the full list:

- **Prize selection heuristic**: pick prizes where the technical bar is high (filters competition) and the spec is concrete (less reviewer ambiguity).
- **LP-0012 qualifies on both fronts.** Most builders will struggle with the panic-survival problem; the spec is precise.
- **Time-allocation alternative**: pursue 2-3 smaller / less-competitive prizes in the same 10 days for diversification.

## Strategic recommendations

If you decide to pursue:

1. **Start the panic-hook prototype TODAY.** Two hours. Even if you don't commit further, you'll know whether the design is feasible.
2. **Post in the relevant community channel within 24 hours.** "Working on LP-0012, planning to submit by <date>." Signals intent + may discourage parallel attempts.
3. **Build with the bear case in mind.** If the cycle bench numbers are unflattering, you've still met the criterion (documented).
4. **Don't over-engineer the privacy path.** It's the highest-cost lowest-clarity area. Document a design, skip the implementation if behind.

If you decide NOT to pursue:

1. The doc package you're reading is **transferable** — donate it to the LEZ community as a design RFC. Costs nothing, builds rapport.
2. Look at adjacent prizes that overlap LEZ knowledge — receipts (#442) and simulate_tx (#443) are similar in spirit but smaller in scope.

## The honest summary

This is a **good but not great** opportunity at $1,200 + option value. The expected hourly rate is below your target, but the strategic learning value is high. The deciding factor is whether you can start fast enough to beat the field — that's the dominant uncertainty.

**My recommendation:** spend 2 hours today building the panic-hook prototype. If it works, commit to the 10-day sprint. If it doesn't, walk away with a useful design document and zero sunk cost.

## What success looks like

You submit on day 10. Two weeks later you receive a "PASS" notification and 1,200 USDC. The PR is merged. You're now a recognized contributor to LEZ. You apply the same playbook to the next 3 LP prizes.

In that world, the marginal hour spent on LP-0012 unlocks 3+ future submissions at higher win probability. That's the real bet.

## What failure looks like

You submit on day 10. Two weeks later you receive feedback that another submission landed first. You've spent 80 hours and earned $0 directly. But: you now know LEZ deeply, you have a working events SDK, and you have credibility with the maintainers. You apply to LP-0013 with a 70% win probability instead of 30%.

That's the lower bound. It's still positive EV.

## Decision

Pursue if all are true:

- [ ] Can start within 3 days
- [ ] Can commit 80 hours over 14 days
- [ ] Comfortable with Rust + zkVM concepts (or willing to learn fast)
- [ ] Willing to record + post the video walkthrough
- [ ] Believe LP prizes as a category are worth investing into

Walk away if any are false. The plan is here if you want it.
