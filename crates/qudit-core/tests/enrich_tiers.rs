//! Tier-rule gates for the enrichment module: tertile edges in
//! both directions, tie handling, the no-spread and single-item
//! refusals, and the catalogue-level metric tables the GUI shows.

use std::path::PathBuf;

use qudit_core::Catalog;
use qudit_core::enrich::{Tier, laptop_metrics, part_metrics, tier_for};

fn catalog() -> Catalog {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    Catalog::load_dir(&root.join("catalog")).expect("seed catalog must load")
}

#[test]
fn tertile_edges_three_distinct_values() {
    let values = [10.0, 20.0, 30.0];
    assert_eq!(tier_for(&values, 10.0, true), Some(Tier::Bottom));
    assert_eq!(tier_for(&values, 20.0, true), Some(Tier::Mid));
    assert_eq!(tier_for(&values, 30.0, true), Some(Tier::Top));
}

#[test]
fn tertile_edges_two_values_split_bottom_top() {
    let values = [850.0, 1500.0];
    assert_eq!(tier_for(&values, 850.0, true), Some(Tier::Bottom));
    assert_eq!(tier_for(&values, 1500.0, true), Some(Tier::Top));
}

#[test]
fn tertile_boundary_scores_land_mid_and_top() {
    // Four distinct values give exact 1/3 and 2/3 rank scores.
    let values = [8.0, 12.0, 16.0, 24.0];
    assert_eq!(tier_for(&values, 8.0, true), Some(Tier::Bottom));
    assert_eq!(tier_for(&values, 12.0, true), Some(Tier::Mid));
    assert_eq!(tier_for(&values, 16.0, true), Some(Tier::Top));
    assert_eq!(tier_for(&values, 24.0, true), Some(Tier::Top));
}

#[test]
fn lower_is_better_flips_the_ranking() {
    let prices = [550.0, 850.0, 1300.0];
    assert_eq!(tier_for(&prices, 550.0, false), Some(Tier::Top));
    assert_eq!(tier_for(&prices, 850.0, false), Some(Tier::Mid));
    assert_eq!(tier_for(&prices, 1300.0, false), Some(Tier::Bottom));
    // The same numbers read higher-better invert exactly.
    assert_eq!(tier_for(&prices, 550.0, true), Some(Tier::Bottom));
    assert_eq!(tier_for(&prices, 1300.0, true), Some(Tier::Top));
}

#[test]
fn ties_share_a_tier() {
    // The two 65 W CPUs must tier identically, at the top for a
    // lower-better metric.
    let tdps = [65.0, 65.0, 170.0, 253.0];
    assert_eq!(tier_for(&tdps, 65.0, false), Some(Tier::Top));
    assert_eq!(tier_for(&tdps, 170.0, false), Some(Tier::Mid));
    assert_eq!(tier_for(&tdps, 253.0, false), Some(Tier::Bottom));
}

#[test]
fn no_spread_yields_no_tier() {
    assert_eq!(tier_for(&[4.0, 4.0, 4.0, 4.0], 4.0, true), None);
    assert_eq!(tier_for(&[2.0, 2.0], 2.0, false), None);
}

#[test]
fn single_item_category_yields_no_tier() {
    assert_eq!(tier_for(&[9900.0], 9900.0, false), None);
    assert_eq!(tier_for(&[], 1.0, true), None);
}

#[test]
fn cpu_metrics_carry_the_recorded_tiers() {
    let cat = catalog();
    let cpu = cat.part("cpu-9700x").expect("cpu exists");
    let metrics = part_metrics(&cat, cpu);
    let by_label = |label: &str| metrics.iter().find(|m| m.label == label);
    // 8 cores of {16, 8, 12, 24} is the bottom tertile.
    assert_eq!(
        by_label("Cores").map(|m| (m.value.as_str(), m.tier)),
        Some(("8", Some(Tier::Bottom)))
    );
    // 65 W of {170, 65, 65, 253}, lower-better, tied at the top.
    assert_eq!(
        by_label("TDP").map(|m| (m.value.as_str(), m.tier)),
        Some(("65 W", Some(Tier::Top)))
    );
    // $299 is the cheapest of the four CPUs: top for price.
    assert_eq!(by_label("Price").map(|m| m.tier), Some(Some(Tier::Top)));
}

#[test]
fn no_spread_metric_in_real_catalogue_has_no_chip() {
    let cat = catalog();
    // Every motherboard in the catalogue has 4 memory slots.
    for part in cat.parts_in(qudit_core::Category::Motherboard) {
        let metrics = part_metrics(&cat, part);
        let slots = metrics
            .iter()
            .find(|m| m.label == "Memory slots")
            .expect("motherboards carry a memory-slot metric");
        assert_eq!(slots.tier, None, "{} must not fabricate a tier", part.id);
    }
    // Every memory kit has 2 sticks.
    for part in cat.parts_in(qudit_core::Category::Memory) {
        let metrics = part_metrics(&cat, part);
        let sticks = metrics
            .iter()
            .find(|m| m.label == "Sticks")
            .expect("memory carries a sticks fact");
        assert_eq!(sticks.tier, None);
    }
}

#[test]
fn single_item_categories_have_no_price_chip() {
    let cat = catalog();
    for category in [
        qudit_core::Category::Keyboard,
        qudit_core::Category::Mouse,
        qudit_core::Category::Rack,
        qudit_core::Category::Pdu,
    ] {
        for part in cat.parts_in(category) {
            let metrics = part_metrics(&cat, part);
            assert!(
                metrics.iter().all(|m| m.tier.is_none()),
                "{} is alone in its category and must carry no tier",
                part.id
            );
        }
    }
}

#[test]
fn laptop_price_tiers_span_the_selector() {
    let cat = catalog();
    let fw13 = cat.laptop("laptop-fw13").expect("laptop exists");
    let metrics = laptop_metrics(&cat, fw13);
    assert_eq!(metrics.len(), 1);
    // $1,099 is the joint-cheapest laptop price: top for price.
    assert_eq!(metrics[0].tier, Some(Tier::Top));
    let fw16 = cat.laptop("laptop-fw16").expect("laptop exists");
    let metrics = laptop_metrics(&cat, fw16);
    // $1,699 is the dearest: bottom for price.
    assert_eq!(metrics[0].tier, Some(Tier::Bottom));
}

#[test]
fn every_part_has_metrics_and_an_explanation() {
    let cat = catalog();
    for part in cat.all_parts() {
        let metrics = part_metrics(&cat, part);
        assert!(!metrics.is_empty(), "{} has no metrics", part.id);
        assert!(
            metrics.iter().any(|m| m.label == "Price"),
            "{} has no price metric",
            part.id
        );
        let text = qudit_core::enrich::part_explanation(&cat, part);
        assert!(
            text.contains(&part.name) && text.len() > 40,
            "{} explanation is thin: {text}",
            part.id
        );
    }
    for laptop in cat.all_laptops() {
        let text = qudit_core::enrich::laptop_explanation(laptop);
        assert!(text.contains("serviceability"), "{text}");
    }
}
