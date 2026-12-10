//! Price provider contract tests, driven by recorded fixtures.
//! No test in this file touches the network.

use std::collections::BTreeMap;
use std::path::PathBuf;

use qudit_core::Catalog;
use qudit_core::model::{Category, Part, Spec};
use qudit_core::pricing::{
    AmazonProvider, BestBuyOpenBoxProvider, BestBuyProvider, CatalogProvider, Condition,
    EbayProvider, HttpTransport, NeweggProvider, PriceError, PriceProvider, PriceQuote,
    amazon_page_provider, annotate, apple_refurbished_stub, bh_b2b_stub, bhphotovideo_provider,
    cdw_programme_stub, connection_programme_stub, dell_outlet_stub, dell_refurbished_provider,
    insight_programme_stub, iso_date, lenovo_outlet_stub, microcenter_openbox_provider,
    microcenter_provider, newegg_page_provider, newegg_refurbished_provider,
    parse_bestbuy_openbox_response, parse_decimal_cents, parse_ebay_search_response,
    pcpartpicker_stub, shi_programme_stub, zones_programme_stub,
};

const NOW: i64 = 1_796_601_600; // 2026-12-07T00:00:00Z

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(name);
    std::fs::read_to_string(path).expect("fixture readable")
}

struct FixtureTransport {
    body: String,
}

impl HttpTransport for FixtureTransport {
    fn get(&self, _url: &str) -> Result<String, PriceError> {
        Ok(self.body.clone())
    }
}

fn cpu_with_skus(skus: &[(&str, &str)]) -> Part {
    Part {
        id: "cpu-test".to_string(),
        name: "Test CPU".to_string(),
        maker: "Test".to_string(),
        category: Category::Cpu,
        price_cents: 50_000,
        source: "test".to_string(),
        skus: skus
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect(),
        spec: Spec::Plain,
    }
}

#[test]
fn bestbuy_fixture_parses_to_cents() {
    let provider = BestBuyProvider {
        api_key: Some("test-key".to_string()),
        transport: FixtureTransport {
            body: fixture("bestbuy_products.json"),
        },
    };
    let part = cpu_with_skus(&[("bestbuy", "6580901")]);
    let quote = provider.quote(&part, NOW).expect("fixture quote");
    assert_eq!(quote.price_cents, 44_999);
    assert_eq!(quote.vendor, "bestbuy");
    assert_eq!(quote.fetched_at_unix, NOW);
}

#[test]
fn bestbuy_without_key_names_the_owner_act() {
    let provider = BestBuyProvider {
        api_key: None,
        transport: FixtureTransport {
            body: String::new(),
        },
    };
    let part = cpu_with_skus(&[("bestbuy", "6580901")]);
    let err = provider.quote(&part, NOW).expect_err("no key, no quote");
    match err {
        PriceError::MissingCredential {
            owner_act, env_var, ..
        } => {
            assert!(
                owner_act.contains("developer.bestbuy.com"),
                "act: {owner_act}"
            );
            assert_eq!(env_var, "QUDIT_BESTBUY_API_KEY");
        }
        other => panic!("expected MissingCredential, got {other:?}"),
    }
}

#[test]
fn bestbuy_without_sku_mapping_is_typed() {
    let provider = BestBuyProvider {
        api_key: Some("test-key".to_string()),
        transport: FixtureTransport {
            body: fixture("bestbuy_products.json"),
        },
    };
    let part = cpu_with_skus(&[]);
    let err = provider
        .quote(&part, NOW)
        .expect_err("no mapping, no quote");
    assert!(matches!(err, PriceError::NoMapping { .. }));
}

#[test]
fn ebay_fixture_parses_decimal_exactly() {
    let quote = parse_ebay_search_response(&fixture("ebay_search.json"), NOW).expect("parse");
    assert_eq!(quote.price_cents, 42_999);
    assert_eq!(quote.currency, "USD");
}

#[test]
fn ebay_without_keyset_names_the_owner_act() {
    let provider = EbayProvider {
        client_id: None,
        client_secret: None,
    };
    let part = cpu_with_skus(&[("ebay", "anything")]);
    let err = provider.quote(&part, NOW).expect_err("no keyset, no quote");
    match err {
        PriceError::MissingCredential { owner_act, .. } => {
            assert!(owner_act.contains("developer.ebay.com"), "act: {owner_act}");
        }
        other => panic!("expected MissingCredential, got {other:?}"),
    }
}

#[test]
fn amazon_is_unavailable_with_the_retirement_reason() {
    let part = cpu_with_skus(&[]);
    let err = AmazonProvider
        .quote(&part, NOW)
        .expect_err("amazon cannot quote");
    match err {
        PriceError::Unavailable { reason, .. } => {
            assert!(reason.contains("retired"), "reason: {reason}");
            assert!(reason.contains("10 qualifying sales"), "reason: {reason}");
        }
        other => panic!("expected Unavailable, got {other:?}"),
    }
}

#[test]
fn newegg_is_unavailable_because_no_public_api_exists() {
    let part = cpu_with_skus(&[]);
    let err = NeweggProvider
        .quote(&part, NOW)
        .expect_err("newegg cannot quote");
    match err {
        PriceError::Unavailable { reason, .. } => {
            assert!(
                reason.contains("no public product/price API"),
                "reason: {reason}"
            );
        }
        other => panic!("expected Unavailable, got {other:?}"),
    }
}

#[test]
fn decimal_cents_parser_is_exact_and_strict() {
    assert_eq!(parse_decimal_cents("429.99").expect("ok"), 42_999);
    assert_eq!(parse_decimal_cents("0.5").expect("ok"), 50);
    assert_eq!(parse_decimal_cents("12").expect("ok"), 1_200);
    assert!(parse_decimal_cents("12.345").is_err());
    assert!(parse_decimal_cents("abc").is_err());
    assert!(parse_decimal_cents("-5").is_err());
    assert!(parse_decimal_cents("").is_err());
}

#[test]
fn annotations_render_fetch_date_and_staleness() {
    let cat = Catalog::load_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog"))
        .expect("catalog loads");
    let provider = CatalogProvider {
        as_of_unix: cat.rules.catalog_as_of_unix,
    };
    let part = cat.part("cpu-7950x").expect("part exists").clone();
    let quote = provider.quote(&part, NOW).expect("catalog quote");
    let fresh = annotate(&quote, NOW, &cat.rules);
    assert!(fresh.contains("2026-12-07"), "line: {fresh}");
    assert!(!fresh.contains("STALE"), "line: {fresh}");
    let later = NOW + 10 * 86_400;
    let stale = annotate(&quote, later, &cat.rules);
    assert!(stale.contains("STALE"), "line: {stale}");
}

#[test]
fn iso_date_known_values() {
    assert_eq!(iso_date(0), "1970-01-01");
    assert_eq!(iso_date(1_796_601_600), "2026-12-07");
    assert_eq!(iso_date(951_782_400), "2000-02-29");
}

fn transport(body: String) -> FixtureTransport {
    FixtureTransport { body }
}

#[test]
fn newegg_page_fixture_parses_json_ld_offer() {
    let provider = newegg_page_provider(transport(fixture("newegg_product.html")));
    let part = cpu_with_skus(&[("newegg", "N82E16820147861")]);
    let quote = provider.quote(&part, NOW).expect("fixture quote");
    assert_eq!(quote.price_cents, 38_795);
    assert_eq!(quote.vendor, "newegg");
    assert_eq!(quote.route, "newegg-page-query");
    assert_eq!(quote.condition, Condition::New);
    assert!(
        quote
            .url
            .as_deref()
            .is_some_and(|u| u.contains("N82E16820147861")),
        "url: {:?}",
        quote.url
    );
}

#[test]
fn newegg_refurbished_fixture_is_refurbished_class() {
    let provider = newegg_refurbished_provider(transport(fixture("newegg_refurb_product.html")));
    let part = cpu_with_skus(&[("newegg-refurb", "N82E16820147861")]);
    let quote = provider.quote(&part, NOW).expect("fixture quote");
    assert_eq!(quote.price_cents, 21_999);
    assert_eq!(quote.condition, Condition::Refurbished);
}

#[test]
fn amazon_page_fixture_parses_buy_box() {
    let provider = amazon_page_provider(transport(fixture("amazon_product.html")));
    let part = cpu_with_skus(&[("amazon", "B0BHJJ9Y77")]);
    let quote = provider.quote(&part, NOW).expect("fixture quote");
    assert_eq!(quote.price_cents, 38_999);
    assert_eq!(quote.route, "amazon-page-query");
    assert_eq!(quote.condition, Condition::New);
}

#[test]
fn amazon_captcha_page_is_blocked_not_parsed() {
    let provider = amazon_page_provider(transport(fixture("amazon_captcha.html")));
    let part = cpu_with_skus(&[("amazon", "B0BHJJ9Y77")]);
    let err = provider.quote(&part, NOW).expect_err("captcha, no quote");
    assert!(matches!(err, PriceError::Blocked { .. }), "got {err:?}");
}

#[test]
fn amazon_page_without_price_is_typed_no_price_found() {
    let provider = amazon_page_provider(transport(
        "<html><body>Currently unavailable</body></html>".to_string(),
    ));
    let part = cpu_with_skus(&[("amazon", "B0BHJJ9Y77")]);
    let err = provider.quote(&part, NOW).expect_err("no price, no quote");
    assert!(
        matches!(err, PriceError::NoPriceFound { .. }),
        "got {err:?}"
    );
}

#[test]
fn microcenter_fixture_carries_store_context() {
    let provider = microcenter_provider(transport(fixture("microcenter_product.html")));
    let part = cpu_with_skus(&[("microcenter", "618588")]);
    let quote = provider.quote(&part, NOW).expect("fixture quote");
    assert_eq!(quote.price_cents, 13_999);
    let note = quote.note.expect("store note");
    assert!(note.contains("Santa Clara"), "note: {note}");
}

#[test]
fn microcenter_openbox_fixture_is_open_box_class() {
    let provider = microcenter_openbox_provider(transport(fixture("microcenter_openbox.html")));
    let part = cpu_with_skus(&[("microcenter", "871418")]);
    let quote = provider.quote(&part, NOW).expect("fixture quote");
    assert_eq!(quote.price_cents, 71_996);
    assert_eq!(quote.condition, Condition::OpenBox);
    let note = quote.note.expect("condition note");
    assert!(note.contains("INCOMPLETE"), "note: {note}");
}

#[test]
fn bh_fixture_parses_json_ld_offer() {
    let provider = bhphotovideo_provider(transport(fixture("bhphotovideo_product.html")));
    let part = cpu_with_skus(&[(
        "bhphotovideo",
        "1726548-REG/samsung_mz_v9p2t0b_am_2tb_990_pro_pcie.html",
    )]);
    let quote = provider.quote(&part, NOW).expect("fixture quote");
    assert_eq!(quote.price_cents, 38_499);
    assert_eq!(quote.vendor, "bhphotovideo");
}

#[test]
fn bestbuy_openbox_fixture_parses_as_open_box() {
    let provider = BestBuyOpenBoxProvider {
        api_key: Some("test-key".to_string()),
        transport: transport(fixture("bestbuy_openbox.json")),
    };
    let part = cpu_with_skus(&[("bestbuy", "6523595")]);
    let quote = provider.quote(&part, NOW).expect("fixture quote");
    assert_eq!(quote.price_cents, 21_999);
    assert_eq!(quote.condition, Condition::OpenBox);
    assert_eq!(quote.route, "bestbuy-openbox-api");
    let note = quote.note.expect("grade note");
    assert!(note.contains("Excellent"), "note: {note}");
}

#[test]
fn bestbuy_openbox_without_key_names_the_owner_act() {
    let provider = BestBuyOpenBoxProvider {
        api_key: None,
        transport: transport(String::new()),
    };
    let part = cpu_with_skus(&[("bestbuy", "6523595")]);
    let err = provider.quote(&part, NOW).expect_err("no key, no quote");
    match err {
        PriceError::MissingCredential { env_var, .. } => {
            assert_eq!(env_var, "QUDIT_BESTBUY_API_KEY");
        }
        other => panic!("expected MissingCredential, got {other:?}"),
    }
}

#[test]
fn bestbuy_openbox_empty_results_is_no_price_found() {
    let err = parse_bestbuy_openbox_response("{\"results\":[]}", "6523595", NOW)
        .expect_err("no offers, no quote");
    assert!(
        matches!(err, PriceError::NoPriceFound { .. }),
        "got {err:?}"
    );
}

#[test]
fn dell_refurbished_fixture_parses_grade_and_warranty() {
    let provider = dell_refurbished_provider(transport(fixture("dell_refurbished_product.html")));
    let part = cpu_with_skus(&[("dell-refurbished", "item/latitude-5440")]);
    let quote = provider.quote(&part, NOW).expect("fixture quote");
    assert_eq!(quote.price_cents, 96_900);
    assert_eq!(quote.condition, Condition::Refurbished);
    let note = quote.note.expect("grade note");
    assert!(note.contains("Grade B"), "note: {note}");
    assert!(note.contains("100-day"), "note: {note}");
}

#[test]
fn query_provider_without_mapping_is_typed() {
    let provider = newegg_page_provider(transport(fixture("newegg_product.html")));
    let part = cpu_with_skus(&[]);
    let err = provider
        .quote(&part, NOW)
        .expect_err("no mapping, no quote");
    assert!(matches!(err, PriceError::NoMapping { .. }));
}

#[test]
fn programme_stubs_are_typed_and_name_their_programme() {
    let part = cpu_with_skus(&[]);
    let stubs: Vec<Box<dyn PriceProvider>> = vec![
        Box::new(shi_programme_stub()),
        Box::new(zones_programme_stub()),
        Box::new(cdw_programme_stub()),
        Box::new(insight_programme_stub()),
        Box::new(connection_programme_stub()),
        Box::new(bh_b2b_stub()),
        Box::new(pcpartpicker_stub()),
        Box::new(apple_refurbished_stub()),
        Box::new(lenovo_outlet_stub()),
        Box::new(dell_outlet_stub()),
    ];
    for stub in &stubs {
        let err = stub.quote(&part, NOW).expect_err("stub never quotes");
        assert!(
            matches!(err, PriceError::Unavailable { .. }),
            "{}: got {err:?}",
            stub.name()
        );
    }
    let shi_err = shi_programme_stub()
        .quote(&part, NOW)
        .expect_err("shi stub");
    assert!(format!("{shi_err}").contains("business account"));
    let pcp_err = pcpartpicker_stub()
        .quote(&part, NOW)
        .expect_err("pcpartpicker stub");
    assert!(format!("{pcp_err}").contains("403"));
    let apple_err = apple_refurbished_stub()
        .quote(&part, NOW)
        .expect_err("apple stub");
    assert!(format!("{apple_err}").contains("Certified Refurbished"));
}

#[test]
fn annotation_never_renders_refurbished_like_new() {
    let cat = Catalog::load_dir(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../catalog"))
        .expect("catalog loads");
    let base = PriceQuote {
        vendor: "newegg".to_string(),
        sku: "N82E16820147861".to_string(),
        price_cents: 21_999,
        currency: "USD".to_string(),
        fetched_at_unix: NOW,
        url: None,
        route: "newegg-page-query".to_string(),
        condition: Condition::New,
        note: None,
    };
    let new_line = annotate(&base, NOW, &cat.rules);
    let refurb_line = annotate(
        &PriceQuote {
            condition: Condition::Refurbished,
            ..base
        },
        NOW,
        &cat.rules,
    );
    assert!(new_line.contains("[NEW"), "line: {new_line}");
    assert!(refurb_line.contains("[REFURBISHED"), "line: {refurb_line}");
    assert_ne!(new_line, refurb_line);
}

#[test]
fn sku_maps_are_btreemaps_for_determinism() {
    // Compile-time shape guard: part records expose sorted SKU maps.
    let part = cpu_with_skus(&[("ebay", "1"), ("bestbuy", "2")]);
    let keys: Vec<&String> = part.skus.keys().collect();
    assert_eq!(keys, vec!["bestbuy", "ebay"]);
    let _: &BTreeMap<String, String> = &part.skus;
}
