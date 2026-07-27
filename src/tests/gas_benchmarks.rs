#![cfg(test)]

use soroban_sdk::{
    testutils::Address as _,
    Address, Env, Map, Symbol, Vec,
};
use std::fs;
use std::path::Path;

use crate::{
    compliance_registry::{ComplianceRegistry, ComplianceRegistryClient, KYCStatus},
    rwa_token::{RWAToken, RWATokenClient},
    secondary_market::{SecondaryMarket, SecondaryMarketClient},
};

/// Baseline file for gas consumption regression detection
const BASELINE_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/gas-baseline.json");

/// Maximum allowed increase from baseline (5%)
const GAS_REGRESSION_THRESHOLD_PCT: f64 = 5.0;

/// Read the gas baseline from disk
fn load_baseline() -> serde_json::Value {
    if Path::new(BASELINE_PATH).exists() {
        let contents = fs::read_to_string(BASELINE_PATH)
            .expect("Failed to read gas baseline");
        serde_json::from_str(&contents).expect("Failed to parse gas baseline")
    } else {
        serde_json::json!({})
    }
}

/// Write the gas baseline to disk
fn save_baseline(baseline: &serde_json::Value) {
    let contents = serde_json::to_string_pretty(baseline)
        .expect("Failed to serialize gas baseline");
    fs::write(BASELINE_PATH, contents).expect("Failed to write gas baseline");
}

/// Check a gas measurement against the baseline, reporting regressions
fn check_gas_regression(operation: &str, gas_used: u64) {
    let baseline = load_baseline();
    let baseline_gas = baseline.get(operation)
        .and_then(|v| v.as_u64())
        .unwrap_or(0);

    if baseline_gas == 0 {
        // First run: record the baseline
        let mut new_baseline = baseline.clone();
        new_baseline[operation] = serde_json::json!(gas_used);
        save_baseline(&new_baseline);
        println!(
            "GAS BASELINE: {} = {} units (initial recording)",
            operation, gas_used
        );
        return;
    }

    let increase_pct = if baseline_gas == 0 {
        0.0
    } else {
        ((gas_used as f64 - baseline_gas as f64) / baseline_gas as f64) * 100.0
    };

    println!(
        "GAS BENCH: {} = {} (baseline: {}, delta: {:.1}%)",
        operation, gas_used, baseline_gas, increase_pct
    );

    if increase_pct > GAS_REGRESSION_THRESHOLD_PCT {
        panic!(
            "GAS REGRESSION DETECTED: {} increased by {:.1}% ({} -> {}). \
             Threshold is {}%.",
            operation, increase_pct, baseline_gas, gas_used, GAS_REGRESSION_THRESHOLD_PCT
        );
    }

    // Update baseline if improved
    if gas_used < baseline_gas {
        let mut new_baseline = baseline.clone();
        new_baseline[operation] = serde_json::json!(gas_used);
        save_baseline(&new_baseline);
        println!(
            "GAS BASELINE IMPROVED: {} reduced from {} to {} (updated)",
            operation, baseline_gas, gas_used
        );
    }
}

/// Measure the CPU instructions consumed by `f`.
/// Uses soroban-sdk's `env.budget().cpu_insns()` with delta tracking.
fn measure_gas(env: &Env, f: impl FnOnce()) -> u64 {
    let before = env.budget().cpu_insns();
    f();
    let after = env.budget().cpu_insns();
    after.saturating_sub(before)
}

// ── Helpers ───────────────────────────────────────────────────────────────────

struct GasTestEnv {
    env: Env,
    admin: Address,
    user: Address,
    token: RWATokenClient<'static>,
    compliance: ComplianceRegistryClient<'static>,
}

fn setup_gas_env() -> GasTestEnv {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let user = Address::generate(&env);

    // Deploy compliance
    let compliance_id = env.register_contract(None, ComplianceRegistry);
    let compliance = ComplianceRegistryClient::new(&env, &compliance_id);
    compliance.initialize(&admin, &admin, &false, &false);

    // Deploy token
    let token_id = env.register_contract(None, RWAToken);
    let token = RWATokenClient::new(&env, &token_id);

    let mut metadata = Map::new(&env);
    metadata.set(Symbol::new(&env, "asset_type"), Symbol::new(&env, "real_estate"));

    token.initialize(
        &admin,
        Symbol::new(&env, "GasToken"),
        Symbol::new(&env, "GAS"),
        1_000_000i128,
        6u32,
        Symbol::new(&env, "real_estate"),
        metadata,
        &compliance_id,
        &admin,
    );

    // SAFETY: env lifetime is bound to test scope
    let token: RWATokenClient<'static> = unsafe { core::mem::transmute(token) };
    let compliance: ComplianceRegistryClient<'static> = unsafe { core::mem::transmute(compliance) };

    GasTestEnv { env, admin, user, token, compliance }
}

// ── Gas Benchmarks: RWA Token Operations ─────────────────────────────────────

#[test]
fn gas_bench_mint() {
    let t = setup_gas_env();
    let recipient = Address::generate(&t.env);
    let gas = measure_gas(&t.env, || {
        t.token.mint(&t.admin, &recipient, &1000i128);
    });
    check_gas_regression("mint", gas);
}

#[test]
fn gas_bench_transfer() {
    let t = setup_gas_env();
    let recipient = Address::generate(&t.env);
    t.token.mint(&t.admin, &recipient, &5000i128);
    let gas = measure_gas(&t.env, || {
        t.token.transfer(&t.admin, &recipient, &100i128);
    });
    check_gas_regression("transfer", gas);
}

#[test]
fn gas_bench_burn() {
    let t = setup_gas_env();
    let gas = measure_gas(&t.env, || {
        t.token.burn(&t.admin, &100i128);
    });
    check_gas_regression("burn", gas);
}

#[test]
fn gas_bench_lock_tokens() {
    let t = setup_gas_env();
    let gas = measure_gas(&t.env, || {
        t.token.lock_tokens(&t.admin, &t.admin, &100i128, &3600u64);
    });
    check_gas_regression("lock_tokens", gas);
}

#[test]
fn gas_bench_unlock_tokens() {
    let t = setup_gas_env();
    t.token.lock_tokens(&t.admin, &t.admin, &100i128, &3600u64);
    let gas = measure_gas(&t.env, || {
        t.token.unlock_tokens(&t.admin, &t.admin, &100i128);
    });
    check_gas_regression("unlock_tokens", gas);
}

#[test]
fn gas_bench_pause() {
    let t = setup_gas_env();
    let gas = measure_gas(&t.env, || {
        t.token.pause(&t.admin);
    });
    check_gas_regression("pause", gas);
}

#[test]
fn gas_bench_get_token_info() {
    let t = setup_gas_env();
    let gas = measure_gas(&t.env, || {
        let _info = t.token.get_token_info();
    });
    check_gas_regression("get_token_info", gas);
}

#[test]
fn gas_bench_get_balance() {
    let t = setup_gas_env();
    let gas = measure_gas(&t.env, || {
        let _balance = t.token.get_balance(&t.admin);
    });
    check_gas_regression("get_balance", gas);
}

// ── Gas Benchmarks: Compliance Registry ──────────────────────────────────────

#[test]
fn gas_bench_update_kyc() {
    let t = setup_gas_env();
    let kyc = KYCStatus {
        is_verified: true,
        verification_level: 2,
        expiry_date: t.env.ledger().timestamp() + 86400 * 365,
        jurisdiction: Symbol::new(&t.env, "US"),
        is_accredited: true,
        risk_score: 3,
        aml_flags: Vec::new(&t.env),
    };
    let gas = measure_gas(&t.env, || {
        t.compliance.update_kyc_status(&t.admin, &t.user, kyc.clone());
    });
    check_gas_regression("update_kyc_status", gas);
}

#[test]
fn gas_bench_add_to_blacklist() {
    let t = setup_gas_env();
    let gas = measure_gas(&t.env, || {
        t.compliance.add_to_blacklist(
            &t.admin,
            &t.user,
            Symbol::new(&t.env, "compliance_violation"),
        );
    });
    check_gas_regression("add_to_blacklist", gas);
}

#[test]
fn gas_bench_remove_from_blacklist() {
    let t = setup_gas_env();
    t.compliance.add_to_blacklist(&t.admin, &t.user, Symbol::new(&t.env, "test"));
    let gas = measure_gas(&t.env, || {
        t.compliance.remove_from_blacklist(&t.admin, &t.user);
    });
    check_gas_regression("remove_from_blacklist", gas);
}

// ── Gas Benchmarks: Secondary Market ─────────────────────────────────────────

/// Helper to set up a fresh market environment
fn setup_market_env() -> (Env, Address, Address, SecondaryMarketClient) {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let base_token = Address::generate(&env);
    let compliance = Address::generate(&env);
    let dividend = Address::generate(&env);

    let market_id = env.register_contract(None, SecondaryMarket);
    let market = SecondaryMarketClient::new(&env, &market_id);
    // initialize(admin, base_currency, compliance_registry, dividend_distributor, fee_rate_bps, min_order_size)
    market.initialize(&admin, &base_token, &compliance, &dividend, 50, 1);

    (env, admin, base_token, market)
}

#[test]
fn gas_bench_place_order() {
    let (env, admin, base_token, market) = setup_market_env();
    let gas = measure_gas(&env, || {
        // place_order(maker, token_address, side, price, amount, expiry, min_fill)
        market.place_order(
            &admin,
            &base_token,
            Symbol::new(&env, "buy"),
            10_000_000i128,
            1000i128,
            env.ledger().timestamp() + 86400 * 7,
            0,
        );
    });
    check_gas_regression("place_order", gas);
}

#[test]
fn gas_bench_cancel_order() {
    let (env, admin, base_token, market) = setup_market_env();
    // Place an order first
    market.place_order(
        &admin,
        &base_token,
        Symbol::new(&env, "buy"),
        10_000_000i128,
        1000i128,
        env.ledger().timestamp() + 86400 * 7,
        0,
    );
    let gas = measure_gas(&env, || {
        market.cancel_order(&admin, 1u64);
    });
    check_gas_regression("cancel_order", gas);
}

#[test]
fn gas_bench_fill_order() {
    let (env, admin, base_token, market) = setup_market_env();
    let seller = Address::generate(&env);

    // Place sell order
    market.place_order(
        &admin,
        &base_token,
        Symbol::new(&env, "sell"),
        10_000_000i128,
        1000i128,
        env.ledger().timestamp() + 86400 * 7,
        0,
    );
    // Place buy order
    market.place_order(
        &seller,
        &base_token,
        Symbol::new(&env, "buy"),
        10_000_000i128,
        500i128,
        env.ledger().timestamp() + 86400 * 7,
        0,
    );
    let gas = measure_gas(&env, || {
        let _ = market.fill_order(&admin, 1u64, 500i128);
    });
    check_gas_regression("fill_order", gas);
}

// ── Gas Report Printer ───────────────────────────────────────────────────────

/// Run with `-- --nocapture` to see the gas report
#[test]
fn print_gas_report() {
    let baseline = load_baseline();
    if baseline.as_object().map(|o| o.is_empty()).unwrap_or(true) {
        println!("\n📊 GAS REPORT: No baseline data yet.");
        println!("   Run individual benchmarks first to populate the baseline.\n");
    } else {
        println!("\n📊 GAS CONSUMPTION REPORT");
        println!("{:=^60}", "");
        println!("{:<35} {:>10}", "Operation", "Gas (cpu insns)");
        println!("{:-^60}", "");

        let mut entries: Vec<(&str, u64)> = baseline
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_u64().unwrap_or(0)))
            .collect();
        entries.sort_by(|a, b| a.0.cmp(b.0));

        for (op, gas) in &entries {
            println!("{:<35} {:>10}", op, gas);
        }
        println!("{:=^60}\n", "");
    }
}
