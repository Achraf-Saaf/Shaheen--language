# AO-OWNERSHIP-PROGRAM-01 — WP-I Gate Enforcement / No-Bypass — Closure 01

Status: **CLOSED (verification)** — one contract divergence flagged for owner decision
Package: WP-I "production-path wiring; no option/force mode silently bypasses the gate"
Governing contract: `AO-MIR-RECORD-LOCATION-SYNC-1B-CONTRACT-02.md`
Source under review: `src/main.rs`, `src/ownership_gate.rs` (`pipeline_decision`)
Scope of change: **none** (read-only verification)

---

## 1. Authority and scope

The mandate requires that **no illegal program may pass because the ownership gate
was skipped** — not by a flag, an environment variable, a force mode, or an
alternate lowering path. WP-I verifies that property on the shipping driver and
records any divergence. It changes no production code: nothing here is a defect
that requires a fix, and any change that *enabled* a bypass would be a
weakening and is therefore explicitly out of scope.

---

## 2. Findings

### I1 — the gate is evaluated unconditionally at both driver sites

`src/main.rs` contains exactly two ownership-gate enforcement sites, both of
which build an `OwnershipInput` from the shipping semantic arena and evaluate the
MIR directly:

* **site A** (`src/main.rs`, ≈ line 1848) — `[MANDATE] Ownership gate enforcement`;
* **site B** (`src/main.rs`, ≈ line 2412) — `[MANDATE] Ownership gate enforcement (Path B)`.

Site B is the production path (it runs after `inject_drop_loss_for_test` and
before the backend). Both sites use the same hard rule:

```rust
match report.verdict {
    GateVerdict::Accept => {},
    GateVerdict::Reject => { eprintln!("[OWNERSHIP GATE] REJECT"); std::process::exit(1); },
    GateVerdict::Unavailable => { eprintln!("[OWNERSHIP GATE] UNAVAILABLE"); std::process::exit(2); },
}
```

The verdict is evaluated on every run that reaches the site; a non-`Accept`
verdict unconditionally halts with a non-zero exit code. There is no `if`-guard,
no `continue`, and no "log and proceed" branch.

### I2 — `--force` does **not** bypass the gate

`use_force` is never consulted at either gate site. Empirically, on the
use-after-move positive control `witness/A1.sha`:

| Invocation | Exit | Stderr |
|------------|------|--------|
| `shahin A1.sha` | **1** | `[OWNERSHIP GATE] REJECT` |
| `shahin --force A1.sha` | **1** | `[OWNERSHIP GATE] REJECT` |

### I3 — `SHAHIN_NO_MIR_OPT=1` does not bypass the gate

`SHAHIN_NO_MIR_OPT` only disables the *lowering* MIR optimiser; the gate site is
independent. `SHAHIN_NO_MIR_OPT=1 shahin A1.sha` → exit **1**,
`[OWNERSHIP GATE] REJECT`.

### I4 — `--arena` does not bypass the gate

The `--arena` (`ArenaToMir`) path first runs MIR validation; on `A1.sha` that
validation halts the driver before the gate (exit 1, MIR-failure message). With
`--force` the driver proceeds past validation and **reaches the gate**, which
rejects:

| Invocation | Exit | Stderr |
|------------|------|--------|
| `shahin --arena A1.sha` | 1 | (MIR validation failure, pre-gate) |
| `shahin --force --arena A1.sha` | **1** | `[OWNERSHIP GATE] REJECT` |
| `shahin --force --arena A1.sha` with `SHAHIN_NO_MIR_OPT=1` | **1** | `[OWNERSHIP GATE] REJECT` |

So an earlier failure may halt *before* the gate (which is safe — no code is
emitted), but there is no path on which the gate is *skipped* while code is still
produced.

### I5 — `pipeline_decision` is unreachable in the driver (contract divergence)

`ownership_gate::pipeline_decision(verdict, force)` documents the intended
`--force` behaviour — `Reject + force ⇒ ContinueForce { label: "ACCEPT-BY-FORCE" }`,
`Unavailable + force ⇒ ContinueForce { label: "CONTINUE-BY-FORCE" }` — and has a
unit test (`pipeline_decision_force_preserves_original_verdict`).

**It has no callers in `src/main.rs`.** The driver implements its own,
*stricter* rule (I1/I2): a non-`Accept` verdict always halts, regardless of
`--force`. Consequences:

* The shipped behaviour is **stronger** than the documented contract — `--force`
  can never demote an ownership `Reject` to a continue. This is the *desired*
  direction for the mandate (no illegal program passes).
* The gate's `--force` contract and its unit test describe a pathway the shipping
  driver never exercises. This is a documentation/contract divergence, **not** a
  soundness hole.

**Decision (owner, 2026-10-17 - option (a) adopted).** Per the "do not change
without proving necessity" rule and the prohibition on weakening the gate,
`pipeline_decision` is left as-is and the driver is left as-is. Implementing the
documented `--force` continue would *introduce* a bypass, which is contrary to
the mandate. The owner adopted **option (a)**: the contract is amended to state
that **`--force` never overrides the ownership gate** - the shipped, stricter
behaviour **is** the contract, and `pipeline_decision`'s `ContinueForce` labels
are non-normative / test-only. See
`AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md` section D-1. No code changed.

---

## 3. Assessment

| Property | Result |
|----------|--------|
| Gate evaluated on every code-producing path | **HOLDS** |
| `--force` cannot bypass the gate | **HOLDS** |
| `SHAHIN_NO_MIR_OPT` cannot bypass the gate | **HOLDS** |
| `--arena` cannot bypass the gate | **HOLDS** |
| Non-`Accept` never silently becomes success | **HOLDS** |
| Documented `--force` continue semantics implemented by the driver | **NOT IMPLEMENTED (stricter; owner D-1: this IS the contract)** |

No illegal program can pass because the gate was skipped.

---

## 4. Evidence

Environment: `CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2`,
`SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`, witness
`C:\Users\user\AppData\Local\Temp\opencode\witness\A1.sha` (use-after-move
positive control — a Reject witness).

| # | Command (from `A:\wtd\wtd`) | Exit | Gate line in stderr |
|---|-----------------------------|------|---------------------|
| 1 | `shahin A1.sha` | 1 | `[OWNERSHIP GATE] REJECT` |
| 2 | `shahin --force A1.sha` | 1 | `[OWNERSHIP GATE] REJECT` |
| 3 | `set SHAHIN_NO_MIR_OPT=1` + `shahin A1.sha` | 1 | `[OWNERSHIP GATE] REJECT` |
| 4 | `shahin --arena A1.sha` | 1 | (pre-gate MIR validation) |
| 5 | `shahin --force --arena A1.sha` | 1 | `[OWNERSHIP GATE] REJECT` |
| 6 | `set SHAHIN_NO_MIR_OPT=1` + `shahin --force --arena A1.sha` | 1 | `[OWNERSHIP GATE] REJECT` |

Source evidence: `src/main.rs` ≈ 1848 and ≈ 2412 (unconditional `match
report.verdict`); `src/ownership_gate.rs` 1058 (`pipeline_decision`), with no
reference to `pipeline_decision` anywhere in `src/main.rs`.

---

## 5. Exclusions / non-changes

* No production code changed (read-only verification).
* `pipeline_decision` left untouched; the driver left untouched.
* The `--arena` pre-gate MIR validation behaviour is unchanged and out of scope
  (it is a *safe* halt, and its own completeness is filed under the arena-path
  evidence-carrier decision, WP-D doc §4).

---

## 6. Next

The remaining structural item is the **ArenaToMir evidence carrier** (borrow
records + partial-move records), which is the largest false-`Reject` cluster and
is blocked on an owner semantic decision (WP-D doc §4 / program plan §6). After
that: the property / metamorphic / fuzz layers.
