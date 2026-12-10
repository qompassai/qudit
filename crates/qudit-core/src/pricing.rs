//! Vendor price providers.
//!
//! A live price is a *refreshable annotation* on a part — it carries
//! its vendor, SKU, and fetch timestamp, renders its age, and goes
//! STALE past the rules threshold. It never overwrites the catalog
//! reference price.
//!
//! Census summary (2026-12-07, verified against vendor sources;
//! full record in the workspace RECORD.md):
//! - Best Buy Products API: real, free key by email signup; the
//!   adapter below is complete, key read from `QUDIT_BESTBUY_API_KEY`.
//!   The same key unlocks the beta Open Box (Buying Options) API;
//!   `BestBuyOpenBoxProvider` surfaces outlet pricing as OPEN-BOX
//!   annotations, never interchangeable with new prices.
//! - eBay Browse API: real, free; needs a developer keyset (App ID +
//!   Cert ID) and `OAuth2` client credentials. Response parsing is
//!   implemented and fixture-tested; the credentialed call path is a
//!   stub until the Owner creates the keyset.
//! - Amazon PA-API 5.0: retired 2026-05-15. Successor (Creators API)
//!   requires an Associates account with >= 10 qualifying sales in
//!   the trailing 30 days. Stub records this; not a usable route for
//!   an internal tool today.
//! - Newegg: no public product API exists. The developer portal
//!   documents only the Marketplace API for sellers managing their
//!   own listings. Stub records this.
//!
//! Query-price routes (Owner commission 2026-12-07, second census
//! in RECORD.md): on-demand, per-part, user-initiated page queries
//! behind the same trait — never bulk or background collection.
//! Newegg, Micro Center, and B&H product pages carry schema.org
//! JSON-LD offers that a search index extracted from the live pages
//! (cross-checked against human-visible reads); Amazon's buy box
//! sits in `a-offscreen` markup (parser built and fixture-proven;
//! live extraction was NOT demonstrated from the census seat, which
//! could only obtain a stale cached copy — see RECORD.md).
//! `PCPartPicker` returned HTTP 403 to the census fetch and was not
//! retried; it is a stub with the measured reason. B2B contract
//! pricing (CDW, Insight, Connection, SHI, Zones, B&H B2B) is
//! account-gated and lands as typed programme stubs naming the
//! Owner act. Refurbished/open-box prices are a distinct annotation
//! class: `Condition` is part of every quote and always renders.
//!
//! Credentials are read from the environment only, never from disk
//! config, and are never logged.

use std::fmt;

use crate::catalog::Rules;
use crate::model::Part;

/// The condition class of a priced item. Part of every quote and
/// always rendered by [`annotate`]: a refurbished or open-box price
/// must never read as interchangeable with a new price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    New,
    OpenBox,
    Refurbished,
}

impl Condition {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::New => "NEW",
            Self::OpenBox => "OPEN-BOX",
            Self::Refurbished => "REFURBISHED",
        }
    }
}

/// One vendor price observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceQuote {
    pub vendor: String,
    pub sku: String,
    pub price_cents: u64,
    pub currency: String,
    pub fetched_at_unix: i64,
    pub url: Option<String>,
    /// The route that produced the quote (`catalog`, `bestbuy-api`,
    /// `newegg-page-query`, ...). Provenance is part of the
    /// annotation, per the Owner's 2026-12-07 commission.
    pub route: String,
    pub condition: Condition,
    /// Route-specific context the page itself stated: a Micro
    /// Center store stock line, an open-box grade, a refurb
    /// warranty note. Never invented; `None` when the page
    /// stated nothing.
    pub note: Option<String>,
}

/// Why a provider could not produce a quote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriceError {
    /// The provider needs credentials the environment does not
    /// carry. `owner_act` names exactly what the Owner must do.
    MissingCredential {
        provider: &'static str,
        env_var: &'static str,
        owner_act: String,
    },
    /// The part has no SKU mapping for this vendor.
    NoMapping {
        provider: &'static str,
        part_id: String,
    },
    /// The provider cannot serve this use at all (retired API, no
    /// public API). The reason is the census finding, verbatim.
    Unavailable {
        provider: &'static str,
        reason: String,
    },
    /// The vendor refused the query itself: a bot wall, a CAPTCHA,
    /// or an HTTP 403 from the page route. Distinct from a parse
    /// failure — the page never let the query read it.
    Blocked {
        provider: &'static str,
        message: String,
    },
    /// The page loaded but no price could be read from it (out of
    /// stock with no price shown, layout changed, price behind a
    /// store selector). Never a fabricated number.
    NoPriceFound {
        provider: &'static str,
        message: String,
    },
    /// Transport failed (network, HTTP status).
    Transport {
        provider: &'static str,
        message: String,
    },
    /// The response did not match the documented shape.
    Parse {
        provider: &'static str,
        message: String,
    },
}

impl fmt::Display for PriceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingCredential {
                provider,
                env_var,
                owner_act,
            } => {
                write!(
                    f,
                    "{provider}: missing credential {env_var}. Owner act: {owner_act}"
                )
            }
            Self::NoMapping { provider, part_id } => {
                write!(f, "{provider}: no vendor SKU mapped for part {part_id}")
            }
            Self::Unavailable { provider, reason } => write!(f, "{provider}: {reason}"),
            Self::Blocked { provider, message } => write!(f, "{provider}: blocked: {message}"),
            Self::NoPriceFound { provider, message } => {
                write!(f, "{provider}: no price found: {message}")
            }
            Self::Transport { provider, message } => write!(f, "{provider}: transport: {message}"),
            Self::Parse { provider, message } => write!(f, "{provider}: parse: {message}"),
        }
    }
}

impl std::error::Error for PriceError {}

/// The provider contract. Implementations must be deterministic in
/// tests: network access lives behind [`HttpTransport`], and the
/// contract tests drive the parsers with recorded fixtures.
pub trait PriceProvider {
    fn name(&self) -> &'static str;
    /// # Errors
    ///
    /// Returns `PriceError` naming the cause: missing credential,
    /// no SKU mapping, transport failure, or an unparsable response.
    fn quote(&self, part: &Part, now_unix: i64) -> Result<PriceQuote, PriceError>;
}

/// Minimal HTTP GET abstraction so provider request/parse logic is
/// testable without a network.
pub trait HttpTransport {
    /// # Errors
    ///
    /// Returns `PriceError::Transport` when the request fails.
    fn get(&self, url: &str) -> Result<String, PriceError>;
}

/// The offline baseline: the catalog's own reference price, labelled
/// as such, timestamped with the catalog's as-of date.
pub struct CatalogProvider {
    pub as_of_unix: i64,
}

impl PriceProvider for CatalogProvider {
    fn name(&self) -> &'static str {
        "catalog"
    }

    fn quote(&self, part: &Part, _now_unix: i64) -> Result<PriceQuote, PriceError> {
        Ok(PriceQuote {
            vendor: "catalog".to_string(),
            sku: part.id.clone(),
            price_cents: part.price_cents,
            currency: "USD".to_string(),
            fetched_at_unix: self.as_of_unix,
            url: None,
            route: "catalog".to_string(),
            condition: Condition::New,
            note: None,
        })
    }
}

/// Best Buy Products API adapter (complete; needs the Owner's free
/// key in `QUDIT_BESTBUY_API_KEY`).
pub struct BestBuyProvider<T: HttpTransport> {
    pub api_key: Option<String>,
    pub transport: T,
}

impl<T: HttpTransport> BestBuyProvider<T> {
    /// Build the documented products query URL for one SKU.
    #[must_use]
    pub fn query_url(api_key: &str, sku: &str) -> String {
        format!(
            "https://api.bestbuy.com/v1/products(sku={sku})?apiKey={api_key}&show=sku,name,salePrice,regularPrice,url&format=json"
        )
    }
}

impl<T: HttpTransport> PriceProvider for BestBuyProvider<T> {
    fn name(&self) -> &'static str {
        "bestbuy"
    }

    fn quote(&self, part: &Part, now_unix: i64) -> Result<PriceQuote, PriceError> {
        let Some(key) = &self.api_key else {
            return Err(PriceError::MissingCredential {
                provider: "bestbuy",
                env_var: "QUDIT_BESTBUY_API_KEY",
                owner_act: "sign up for a free key at developer.bestbuy.com and store it in \
                            the Secure Vault as QUDIT_BESTBUY_API_KEY"
                    .to_string(),
            });
        };
        let Some(sku) = part.skus.get("bestbuy") else {
            return Err(PriceError::NoMapping {
                provider: "bestbuy",
                part_id: part.id.clone(),
            });
        };
        let body = self.transport.get(&Self::query_url(key, sku))?;
        parse_bestbuy_response(&body, sku, now_unix)
    }
}

/// Parse a Best Buy Products API response body. `salePrice` is a
/// JSON number in dollars; conversion rounds to the nearest cent.
///
/// # Errors
///
/// Returns `PriceError::Parse` when the body is not the
/// documented response shape or the price is negative.
pub fn parse_bestbuy_response(
    body: &str,
    sku: &str,
    now_unix: i64,
) -> Result<PriceQuote, PriceError> {
    let doc: serde_json::Value = serde_json::from_str(body).map_err(|e| PriceError::Parse {
        provider: "bestbuy",
        message: e.to_string(),
    })?;
    let products = doc
        .get("products")
        .and_then(|p| p.as_array())
        .ok_or_else(|| PriceError::Parse {
            provider: "bestbuy",
            message: "response has no products array".to_string(),
        })?;
    let first = products.first().ok_or_else(|| PriceError::Parse {
        provider: "bestbuy",
        message: format!("no product returned for sku {sku}"),
    })?;
    let dollars = first
        .get("salePrice")
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| PriceError::Parse {
            provider: "bestbuy",
            message: "product has no numeric salePrice".to_string(),
        })?;
    if dollars < 0.0 {
        return Err(PriceError::Parse {
            provider: "bestbuy",
            message: "negative salePrice".to_string(),
        });
    }
    let url = first
        .get("url")
        .and_then(|u| u.as_str())
        .map(str::to_string);
    // `dollars` was parsed from JSON (never NaN) and rejected above
    // when negative, so the cast loses neither sign nor sanity.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let price_cents = (dollars * 100.0).round() as u64;
    Ok(PriceQuote {
        vendor: "bestbuy".to_string(),
        sku: sku.to_string(),
        price_cents,
        currency: "USD".to_string(),
        fetched_at_unix: now_unix,
        url,
        route: "bestbuy-api".to_string(),
        condition: Condition::New,
        note: None,
    })
}

/// eBay Browse API: parser implemented; the credentialed call path
/// is a stub until the Owner creates a developer keyset.
pub struct EbayProvider {
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

impl PriceProvider for EbayProvider {
    fn name(&self) -> &'static str {
        "ebay"
    }

    fn quote(&self, part: &Part, _now_unix: i64) -> Result<PriceQuote, PriceError> {
        if self.client_id.is_none() || self.client_secret.is_none() {
            return Err(PriceError::MissingCredential {
                provider: "ebay",
                env_var: "QUDIT_EBAY_CLIENT_ID / QUDIT_EBAY_CLIENT_SECRET",
                owner_act: "create an application keyset at developer.ebay.com under your \
                            eBay account and store App ID + Cert ID in the Secure Vault as \
                            QUDIT_EBAY_CLIENT_ID and QUDIT_EBAY_CLIENT_SECRET"
                    .to_string(),
            });
        }
        let Some(sku) = part.skus.get("ebay") else {
            return Err(PriceError::NoMapping {
                provider: "ebay",
                part_id: part.id.clone(),
            });
        };
        let _ = sku;
        Err(PriceError::Unavailable {
            provider: "ebay",
            reason: "keyset present but the OAuth token exchange is not wired in this \
                     tranche; the Browse response parser is implemented and \
                     fixture-tested (parse_ebay_search_response)"
                .to_string(),
        })
    }
}

/// Parse an eBay Browse `item_summary/search` response: the first
/// item's `price.value` is a decimal string, parsed exactly (no
/// float) into cents.
///
/// # Errors
///
/// Returns `PriceError::Parse` when the body is not the
/// documented response shape or carries no priced item.
pub fn parse_ebay_search_response(body: &str, now_unix: i64) -> Result<PriceQuote, PriceError> {
    let doc: serde_json::Value = serde_json::from_str(body).map_err(|e| PriceError::Parse {
        provider: "ebay",
        message: e.to_string(),
    })?;
    let items = doc
        .get("itemSummaries")
        .and_then(|p| p.as_array())
        .ok_or_else(|| PriceError::Parse {
            provider: "ebay",
            message: "response has no itemSummaries array".to_string(),
        })?;
    let first = items.first().ok_or_else(|| PriceError::Parse {
        provider: "ebay",
        message: "no items returned".to_string(),
    })?;
    let price = first.get("price").ok_or_else(|| PriceError::Parse {
        provider: "ebay",
        message: "item has no price object".to_string(),
    })?;
    let value = price
        .get("value")
        .and_then(|v| v.as_str())
        .ok_or_else(|| PriceError::Parse {
            provider: "ebay",
            message: "price has no string value".to_string(),
        })?;
    let currency = price
        .get("currency")
        .and_then(|v| v.as_str())
        .unwrap_or("USD")
        .to_string();
    let item_id = first
        .get("itemId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let url = first
        .get("itemWebUrl")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    Ok(PriceQuote {
        vendor: "ebay".to_string(),
        sku: item_id,
        price_cents: parse_decimal_cents(value)?,
        currency,
        fetched_at_unix: now_unix,
        url,
        route: "ebay-api".to_string(),
        condition: Condition::New,
        note: None,
    })
}

/// Parse "123.45" into 12345 cents exactly; rejects anything that is
/// not a plain non-negative decimal with at most 2 fraction digits.
///
/// # Errors
///
/// Returns `PriceError::Parse` when the text is not a
/// non-negative decimal amount.
pub fn parse_decimal_cents(text: &str) -> Result<u64, PriceError> {
    decimal_cents_for("ebay", text)
}

/// [`parse_decimal_cents`] with the provider named in the error,
/// for the page-query parsers that share the exact decimal rule.
///
/// # Errors
///
/// Returns `PriceError::Parse` when the text is not a
/// non-negative decimal amount.
pub fn decimal_cents_for(provider: &'static str, text: &str) -> Result<u64, PriceError> {
    let parse_err = || PriceError::Parse {
        provider,
        message: format!("bad decimal price: {text}"),
    };
    let (whole, frac) = match text.split_once('.') {
        Some((w, f)) => (w, f),
        None => (text, "0"),
    };
    if whole.is_empty() || !whole.chars().all(|c| c.is_ascii_digit()) {
        return Err(parse_err());
    }
    if frac.is_empty() || frac.len() > 2 || !frac.chars().all(|c| c.is_ascii_digit()) {
        return Err(parse_err());
    }
    let whole_val: u64 = whole.parse().map_err(|_| parse_err())?;
    let frac_padded = format!("{frac:0<2}");
    let frac_val: u64 = frac_padded.parse().map_err(|_| parse_err())?;
    whole_val
        .checked_mul(100)
        .and_then(|w| w.checked_add(frac_val))
        .ok_or_else(parse_err)
}

/// Amazon: PA-API 5.0 retired 2026-05-15; the Creators API is
/// sales-gated. This provider exists so the refusal is a typed,
/// explained value rather than a missing feature.
pub struct AmazonProvider;

impl PriceProvider for AmazonProvider {
    fn name(&self) -> &'static str {
        "amazon"
    }

    fn quote(&self, _part: &Part, _now_unix: i64) -> Result<PriceQuote, PriceError> {
        Err(PriceError::Unavailable {
            provider: "amazon",
            reason: "PA-API 5.0 was retired on 2026-05-15; the successor Creators API \
                     requires an Amazon Associates account with at least 10 qualifying \
                     sales in the trailing 30 days, which an internal build tool cannot \
                     hold. Owner act (not recommended): maintain an Associates account \
                     meeting the sales threshold, then store Creators API credentials \
                     in the Secure Vault."
                .to_string(),
        })
    }
}

/// Newegg: no public product API exists (census 2026-12-07).
pub struct NeweggProvider;

impl PriceProvider for NeweggProvider {
    fn name(&self) -> &'static str {
        "newegg"
    }

    fn quote(&self, _part: &Part, _now_unix: i64) -> Result<PriceQuote, PriceError> {
        Err(PriceError::Unavailable {
            provider: "newegg",
            reason: "Newegg publishes no public product/price API; developer.newegg.com \
                     documents only the Marketplace API for sellers managing their own \
                     listings. Owner act (not recommended): become a Newegg Marketplace \
                     seller, which exposes only your own listings."
                .to_string(),
        })
    }
}

/// Render a quote as a one-line annotation with its condition
/// class, route, fetch date, and age; appends `STALE` when older
/// than the rules threshold, and the page-stated note when the
/// quote carries one. This is the only sanctioned rendering — a
/// bare price with no date, or a refurbished price rendered like a
/// new one, is a defect per the commission.
#[must_use]
pub fn annotate(quote: &PriceQuote, now_unix: i64, rules: &Rules) -> String {
    let age_days = (now_unix - quote.fetched_at_unix) / 86_400;
    let mut line = format!(
        "{}: {} {} [{} via {}] (fetched {}, {}d ago)",
        quote.vendor,
        crate::session::money(quote.price_cents),
        quote.currency,
        quote.condition.label(),
        quote.route,
        iso_date(quote.fetched_at_unix),
        age_days.max(0)
    );
    if age_days > rules.stale_price_days {
        line.push_str(" STALE");
    }
    if let Some(note) = &quote.note {
        line.push_str(" — ");
        line.push_str(note);
    }
    line
}

/// Format a unix timestamp as `YYYY-MM-DD` (UTC) without a date
/// crate, via the civil-from-days algorithm (Howard Hinnant).
#[must_use]
pub fn iso_date(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

/// Pages are scanned in a bounded window; vendor product pages run
/// to a few MB with the price data in the head or early body.
const PAGE_SCAN_MAX_BYTES: usize = 4_194_304;
/// JSON-LD search bounds: blocks per page, graph depth, nodes.
const JSON_LD_MAX_BLOCKS: usize = 16;
const JSON_LD_MAX_DEPTH: usize = 8;
const JSON_LD_MAX_NODES: usize = 4096;
/// A store/grade note is a short page-stated fragment.
const NOTE_MAX_CHARS: usize = 120;
/// How far past an anchor a price may sit before the read is
/// considered a different element's price.
const PRICE_WINDOW_CHARS: usize = 2_000;

/// The bounded prefix of a page the parsers may scan, cut on a
/// char boundary.
fn scan_window(body: &str) -> &str {
    if body.len() <= PAGE_SCAN_MAX_BYTES {
        return body;
    }
    let mut end = PAGE_SCAN_MAX_BYTES;
    while end > 0 && !body.is_char_boundary(end) {
        end -= 1;
    }
    &body[..end]
}

/// Convert a JSON dollar amount to cents, rejecting non-finite
/// and negative values instead of casting them into nonsense.
///
/// # Errors
///
/// Returns `PriceError::Parse` for a non-finite or negative amount.
fn dollars_to_cents(provider: &'static str, dollars: f64) -> Result<u64, PriceError> {
    if !dollars.is_finite() || dollars < 0.0 {
        return Err(PriceError::Parse {
            provider,
            message: format!("bad dollar price: {dollars}"),
        });
    }
    // `dollars` was checked finite and non-negative above, so the
    // cast loses neither sign nor sanity.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cents = (dollars * 100.0).round() as u64;
    Ok(cents)
}

/// What a page parser read off one product page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PagePrice {
    pub price_cents: u64,
    pub currency: String,
    pub note: Option<String>,
}

/// One schema.org offer lifted out of a page's JSON-LD.
struct JsonLdOffer {
    price_cents: u64,
    currency: String,
    availability: Option<String>,
}

/// Find the first priced offer in a page's JSON-LD blocks.
///
/// # Errors
///
/// Returns `PriceError::Parse` when an offer carries a price that
/// is present but unreadable.
fn json_ld_offer(body: &str, provider: &'static str) -> Result<Option<JsonLdOffer>, PriceError> {
    let body = scan_window(body);
    let mut search_from = 0usize;
    let mut blocks = 0usize;
    while blocks < JSON_LD_MAX_BLOCKS {
        let Some(rel) = body[search_from..].find("application/ld+json") else {
            break;
        };
        let tag_start = search_from + rel;
        let Some(gt_rel) = body[tag_start..].find('>') else {
            break;
        };
        let content_start = tag_start + gt_rel + 1;
        let Some(end_rel) = body[content_start..].find("</script>") else {
            break;
        };
        let block = &body[content_start..content_start + end_rel];
        blocks += 1;
        search_from = content_start + end_rel;
        let Ok(doc) = serde_json::from_str::<serde_json::Value>(block) else {
            continue;
        };
        if let Some(offer) = find_offer(&doc, provider)? {
            return Ok(Some(offer));
        }
    }
    Ok(None)
}

/// Depth-capped, node-capped iterative search for an `offers`
/// member: page JSON is untrusted input, so no recursion.
fn find_offer(
    root: &serde_json::Value,
    provider: &'static str,
) -> Result<Option<JsonLdOffer>, PriceError> {
    let mut stack: Vec<(&serde_json::Value, usize)> = vec![(root, 0)];
    let mut visited = 0usize;
    while let Some((value, depth)) = stack.pop() {
        visited += 1;
        if visited > JSON_LD_MAX_NODES {
            break;
        }
        let found = match value.get("offers") {
            Some(offers) => offer_from(offers, provider)?,
            None => None,
        };
        if let Some(offer) = found {
            return Ok(Some(offer));
        }
        if depth < JSON_LD_MAX_DEPTH {
            match value {
                serde_json::Value::Object(map) => {
                    for child in map.values() {
                        stack.push((child, depth + 1));
                    }
                }
                serde_json::Value::Array(items) => {
                    for child in items {
                        stack.push((child, depth + 1));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(None)
}

fn offer_from(
    offers: &serde_json::Value,
    provider: &'static str,
) -> Result<Option<JsonLdOffer>, PriceError> {
    let candidates: Vec<&serde_json::Value> = match offers {
        serde_json::Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    for offer in candidates {
        let Some(price) = offer.get("price") else {
            continue;
        };
        let price_cents = match price {
            serde_json::Value::Number(n) => {
                let Some(d) = n.as_f64() else { continue };
                dollars_to_cents(provider, d)?
            }
            serde_json::Value::String(s) => decimal_cents_for(provider, s.trim())?,
            _ => continue,
        };
        let currency = offer
            .get("priceCurrency")
            .and_then(|c| c.as_str())
            .unwrap_or("USD")
            .to_string();
        let availability = offer
            .get("availability")
            .and_then(|a| a.as_str())
            .map(|a| a.rsplit('/').next().unwrap_or(a).to_string());
        return Ok(Some(JsonLdOffer {
            price_cents,
            currency,
            availability,
        }));
    }
    Ok(None)
}

/// The first `$…` amount within a bounded window after `marker`,
/// or `None` when the window carries no amount. Bounding the
/// window is what stops an out-of-stock block's missing price from
/// being "found" in a related-items carousel further down.
///
/// # Errors
///
/// Returns `PriceError::Parse` when an amount is present but not a
/// plain decimal.
fn money_after(
    body: &str,
    marker: &str,
    provider: &'static str,
) -> Result<Option<u64>, PriceError> {
    let Some(start) = body.find(marker) else {
        return Ok(None);
    };
    let window: String = body[start..].chars().take(PRICE_WINDOW_CHARS).collect();
    let Some(dollar) = window.find('$') else {
        return Ok(None);
    };
    let digits: String = window[dollar + 1..]
        .chars()
        .take(16)
        .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
        .collect();
    let cleaned = digits.replace(',', "");
    let cleaned = cleaned.trim_end_matches('.');
    if cleaned.is_empty() {
        return Ok(None);
    }
    Ok(Some(decimal_cents_for(provider, cleaned)?))
}

/// The digit run inside the first `<tag>…</tag>` in `window`
/// (Newegg's split whole/cents price markup).
fn tag_digits(window: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let start = window.find(&open)? + open.len();
    let digits: String = window[start..]
        .chars()
        .take(16)
        .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == '.')
        .collect();
    let cleaned = digits.replace(',', "");
    let cleaned = cleaned.trim_start_matches('.').trim_end_matches('.');
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

/// Parse an Amazon product page: the buy box is an `a-offscreen`
/// amount inside the core price block, with a whole/fraction split
/// markup as the second shape. A robot-check page is `Blocked`,
/// never a parse failure.
///
/// # Errors
///
/// Returns `PriceError::Blocked` for a CAPTCHA page,
/// `PriceError::NoPriceFound` when no buy-box price element is
/// present, and `PriceError::Parse` for an unreadable amount.
pub fn parse_amazon_page(body: &str, provider: &'static str) -> Result<PagePrice, PriceError> {
    let body = scan_window(body);
    for marker in [
        "Enter the characters you see below",
        "Type the characters you see in this image",
        "To discuss automated access to Amazon data",
    ] {
        if body.contains(marker) {
            return Err(PriceError::Blocked {
                provider,
                message: "amazon served a robot-check (CAPTCHA) page".to_string(),
            });
        }
    }
    for anchor in ["corePrice_feature_div", "priceToPay"] {
        if let Some(cents) = money_after(body, anchor, provider)? {
            return Ok(PagePrice {
                price_cents: cents,
                currency: "USD".to_string(),
                note: None,
            });
        }
    }
    let whole = tag_digits(body, "span class=\"a-price-whole\"");
    let frac = tag_digits(body, "span class=\"a-price-fraction\"");
    if let (Some(whole), Some(frac)) = (whole, frac) {
        return Ok(PagePrice {
            price_cents: decimal_cents_for(provider, &format!("{whole}.{frac}"))?,
            currency: "USD".to_string(),
            note: None,
        });
    }
    Err(PriceError::NoPriceFound {
        provider,
        message: "no buy-box price element in the page".to_string(),
    })
}

/// Parse a Newegg product page: schema.org JSON-LD offer first
/// (the shape a search index extracted from the live page), the
/// visible `price-current` whole/cents markup as fallback. The
/// same parser serves the refurbished storefront; the provider
/// supplies the condition class.
///
/// # Errors
///
/// Returns `PriceError::NoPriceFound` when neither shape carries
/// a price, and `PriceError::Parse` for an unreadable amount.
pub fn parse_newegg_page(body: &str, provider: &'static str) -> Result<PagePrice, PriceError> {
    let body = scan_window(body);
    if let Some(offer) = json_ld_offer(body, provider)? {
        return Ok(PagePrice {
            price_cents: offer.price_cents,
            currency: offer.currency,
            note: offer.availability.map(|a| format!("availability: {a}")),
        });
    }
    if let Some(start) = body.find("price-current") {
        let window: String = body[start..].chars().take(300).collect();
        if let (Some(whole), Some(frac)) =
            (tag_digits(&window, "strong"), tag_digits(&window, "sup"))
        {
            return Ok(PagePrice {
                price_cents: decimal_cents_for(provider, &format!("{whole}.{frac}"))?,
                currency: "USD".to_string(),
                note: None,
            });
        }
    }
    Err(PriceError::NoPriceFound {
        provider,
        message: "no JSON-LD offer or price-current price in the page".to_string(),
    })
}

/// Parse a Micro Center product page: JSON-LD offer plus the
/// page's own store context. Micro Center is in-store-pickup
/// heavy, so the stock line (and, on open-box pages, the as-is
/// condition text) rides along as the quote's note.
///
/// # Errors
///
/// Returns `PriceError::NoPriceFound` when the page carries no
/// JSON-LD offer, and `PriceError::Parse` for an unreadable amount.
pub fn parse_microcenter_page(body: &str, provider: &'static str) -> Result<PagePrice, PriceError> {
    let body = scan_window(body);
    let Some(offer) = json_ld_offer(body, provider)? else {
        return Err(PriceError::NoPriceFound {
            provider,
            message: "no JSON-LD offer in the page".to_string(),
        });
    };
    let mut notes: Vec<String> = Vec::new();
    if let Some(store) = store_stock_note(body) {
        notes.push(store);
    }
    if body.contains("INCOMPLETE") {
        notes.push("open-box condition: INCOMPLETE (sold as-is)".to_string());
    }
    if body.contains("remaining manufacturer warranty") {
        notes.push("remaining manufacturer warranty".to_string());
    }
    if notes.is_empty() {
        notes.extend(
            offer
                .availability
                .iter()
                .map(|av| format!("availability: {av}")),
        );
    }
    Ok(PagePrice {
        price_cents: offer.price_cents,
        currency: offer.currency,
        note: if notes.is_empty() {
            None
        } else {
            Some(notes.join("; "))
        },
    })
}

/// The `… in stock at <Store>` fragment a Micro Center page states
/// for the selected store, bounded and terminator-cut.
fn store_stock_note(body: &str) -> Option<String> {
    let start = body.find("in stock at ")? + "in stock at ".len();
    let tail: String = body[start..].chars().take(NOTE_MAX_CHARS).collect();
    let end = tail.find(['<', '"', '\n'])?;
    let store = tail[..end].trim();
    if store.is_empty() {
        None
    } else {
        Some(format!("in stock at {store}"))
    }
}

/// Parse a B&H product page: schema.org JSON-LD offer (the shape a
/// search index extracted from the live page).
///
/// # Errors
///
/// Returns `PriceError::NoPriceFound` when the page carries no
/// JSON-LD offer, and `PriceError::Parse` for an unreadable amount.
pub fn parse_bh_page(body: &str, provider: &'static str) -> Result<PagePrice, PriceError> {
    let body = scan_window(body);
    let Some(offer) = json_ld_offer(body, provider)? else {
        return Err(PriceError::NoPriceFound {
            provider,
            message: "no JSON-LD offer in the page".to_string(),
        });
    };
    Ok(PagePrice {
        price_cents: offer.price_cents,
        currency: offer.currency,
        note: offer.availability.map(|a| format!("availability: {a}")),
    })
}

/// Parse a Dell Refurbished (dellrefurbished.com, the off-lease
/// DFS store) product page: the server-rendered price span, plus
/// the cosmetic grade and warranty the page states.
///
/// # Errors
///
/// Returns `PriceError::NoPriceFound` when no price span is
/// present, and `PriceError::Parse` for an unreadable amount.
pub fn parse_dell_refurbished_page(
    body: &str,
    provider: &'static str,
) -> Result<PagePrice, PriceError> {
    let body = scan_window(body);
    let Some(cents) = money_after(body, "class=\"price\"", provider)? else {
        return Err(PriceError::NoPriceFound {
            provider,
            message: "no price span in the page".to_string(),
        });
    };
    let mut notes: Vec<String> = Vec::new();
    for grade in ["Grade A", "Grade B", "Grade C"] {
        if body.contains(grade) {
            notes.push(grade.to_string());
            break;
        }
    }
    if body.contains("100-day") {
        notes.push("100-day warranty stated on page".to_string());
    }
    Ok(PagePrice {
        price_cents: cents,
        currency: "USD".to_string(),
        note: if notes.is_empty() {
            None
        } else {
            Some(notes.join("; "))
        },
    })
}

fn amazon_dp_url(asin: &str) -> String {
    format!("https://www.amazon.com/dp/{asin}")
}

fn newegg_item_url(item: &str) -> String {
    format!("https://www.newegg.com/p/{item}")
}

fn microcenter_product_url(product_id: &str) -> String {
    format!("https://www.microcenter.com/product/{product_id}")
}

fn microcenter_openbox_url(product_id: &str) -> String {
    format!("https://www.microcenter.com/product/{product_id}?ob=1")
}

fn bh_product_url(path: &str) -> String {
    format!("https://www.bhphotovideo.com/c/product/{path}")
}

fn dell_refurbished_url(path: &str) -> String {
    format!("https://www.dellrefurbished.com/{path}")
}

/// A page-query price route: one user-initiated GET of one part's
/// product page, parsed by a recorded-shape parser. There is no
/// crawl, no pagination, and no background mode — a query exists
/// only because a surface asked for this part's price just now.
pub struct PageQueryProvider<T: HttpTransport> {
    pub transport: T,
    pub provider: &'static str,
    pub vendor: &'static str,
    pub route: &'static str,
    pub sku_key: &'static str,
    pub condition: Condition,
    pub url_for: fn(&str) -> String,
    pub parse: fn(&str, &'static str) -> Result<PagePrice, PriceError>,
}

impl<T: HttpTransport> PriceProvider for PageQueryProvider<T> {
    fn name(&self) -> &'static str {
        self.provider
    }

    fn quote(&self, part: &Part, now_unix: i64) -> Result<PriceQuote, PriceError> {
        let Some(sku) = part.skus.get(self.sku_key) else {
            return Err(PriceError::NoMapping {
                provider: self.provider,
                part_id: part.id.clone(),
            });
        };
        let url = (self.url_for)(sku);
        let body = self.transport.get(&url)?;
        let page = (self.parse)(&body, self.provider)?;
        Ok(PriceQuote {
            vendor: self.vendor.to_string(),
            sku: sku.clone(),
            price_cents: page.price_cents,
            currency: page.currency,
            fetched_at_unix: now_unix,
            url: Some(url),
            route: self.route.to_string(),
            condition: self.condition,
            note: page.note,
        })
    }
}

/// Amazon product-page query route (parser fixture-proven; live
/// extraction not yet demonstrated — see the module census).
pub fn amazon_page_provider<T: HttpTransport>(transport: T) -> PageQueryProvider<T> {
    PageQueryProvider {
        transport,
        provider: "amazon-page",
        vendor: "amazon",
        route: "amazon-page-query",
        sku_key: "amazon",
        condition: Condition::New,
        url_for: amazon_dp_url,
        parse: parse_amazon_page,
    }
}

/// Newegg product-page query route (JSON-LD shape extracted from
/// the live page by a search index and cross-checked).
pub fn newegg_page_provider<T: HttpTransport>(transport: T) -> PageQueryProvider<T> {
    PageQueryProvider {
        transport,
        provider: "newegg-page",
        vendor: "newegg",
        route: "newegg-page-query",
        sku_key: "newegg",
        condition: Condition::New,
        url_for: newegg_item_url,
        parse: parse_newegg_page,
    }
}

/// Newegg refurbished-storefront query route: same page shape,
/// REFURBISHED condition class.
pub fn newegg_refurbished_provider<T: HttpTransport>(transport: T) -> PageQueryProvider<T> {
    PageQueryProvider {
        transport,
        provider: "newegg-refurbished",
        vendor: "newegg",
        route: "newegg-refurb-page-query",
        sku_key: "newegg-refurb",
        condition: Condition::Refurbished,
        url_for: newegg_item_url,
        parse: parse_newegg_page,
    }
}

/// Micro Center product-page query route, with store context.
pub fn microcenter_provider<T: HttpTransport>(transport: T) -> PageQueryProvider<T> {
    PageQueryProvider {
        transport,
        provider: "microcenter",
        vendor: "microcenter",
        route: "microcenter-page-query",
        sku_key: "microcenter",
        condition: Condition::New,
        url_for: microcenter_product_url,
        parse: parse_microcenter_page,
    }
}

/// Micro Center open-box query route: the product page's `?ob=1`
/// view; OPEN-BOX class with the page's as-is condition text.
pub fn microcenter_openbox_provider<T: HttpTransport>(transport: T) -> PageQueryProvider<T> {
    PageQueryProvider {
        transport,
        provider: "microcenter-openbox",
        vendor: "microcenter",
        route: "microcenter-openbox-query",
        sku_key: "microcenter",
        condition: Condition::OpenBox,
        url_for: microcenter_openbox_url,
        parse: parse_microcenter_page,
    }
}

/// B&H public product-page query route (public list prices; the
/// B2B programme is a separate account-gated stub).
pub fn bhphotovideo_provider<T: HttpTransport>(transport: T) -> PageQueryProvider<T> {
    PageQueryProvider {
        transport,
        provider: "bhphotovideo",
        vendor: "bhphotovideo",
        route: "bh-page-query",
        sku_key: "bhphotovideo",
        condition: Condition::New,
        url_for: bh_product_url,
        parse: parse_bh_page,
    }
}

/// Dell Refurbished (off-lease DFS store) query route:
/// REFURBISHED class, grade and warranty in the note.
pub fn dell_refurbished_provider<T: HttpTransport>(transport: T) -> PageQueryProvider<T> {
    PageQueryProvider {
        transport,
        provider: "dell-refurbished",
        vendor: "dell-refurbished",
        route: "dell-refurbished-page-query",
        sku_key: "dell-refurbished",
        condition: Condition::Refurbished,
        url_for: dell_refurbished_url,
        parse: parse_dell_refurbished_page,
    }
}

/// Best Buy Open Box (Buying Options) API adapter: the Products
/// API's sibling beta endpoint, on the same free key. Open-box
/// offers are per-SKU and per-grade; the quote takes the first
/// (lowest) offer and records the grade in the note.
pub struct BestBuyOpenBoxProvider<T: HttpTransport> {
    pub api_key: Option<String>,
    pub transport: T,
}

impl<T: HttpTransport> BestBuyOpenBoxProvider<T> {
    /// Build the documented open-box query URL for one SKU.
    #[must_use]
    pub fn query_url(api_key: &str, sku: &str) -> String {
        format!("https://api.bestbuy.com/beta/products/{sku}/openBox?apiKey={api_key}")
    }
}

impl<T: HttpTransport> PriceProvider for BestBuyOpenBoxProvider<T> {
    fn name(&self) -> &'static str {
        "bestbuy-openbox"
    }

    fn quote(&self, part: &Part, now_unix: i64) -> Result<PriceQuote, PriceError> {
        let Some(key) = &self.api_key else {
            return Err(PriceError::MissingCredential {
                provider: "bestbuy-openbox",
                env_var: "QUDIT_BESTBUY_API_KEY",
                owner_act: "sign up for a free key at developer.bestbuy.com and store it in \
                            the Secure Vault as QUDIT_BESTBUY_API_KEY (the same key as the \
                            Products API)"
                    .to_string(),
            });
        };
        let Some(sku) = part.skus.get("bestbuy") else {
            return Err(PriceError::NoMapping {
                provider: "bestbuy-openbox",
                part_id: part.id.clone(),
            });
        };
        let body = self.transport.get(&Self::query_url(key, sku))?;
        parse_bestbuy_openbox_response(&body, sku, now_unix)
    }
}

/// Parse a Best Buy Open Box API response body: `results[]` with
/// `prices.current` in dollars, `links.web`, and an optional
/// `grade`. An empty result set is `NoPriceFound`, not a parse
/// failure — the API answered; there are simply no open-box units.
///
/// # Errors
///
/// Returns `PriceError::Parse` when the body is not the documented
/// response shape, and `PriceError::NoPriceFound` when it carries
/// no offers.
pub fn parse_bestbuy_openbox_response(
    body: &str,
    sku: &str,
    now_unix: i64,
) -> Result<PriceQuote, PriceError> {
    let provider = "bestbuy-openbox";
    let doc: serde_json::Value = serde_json::from_str(body).map_err(|e| PriceError::Parse {
        provider,
        message: e.to_string(),
    })?;
    let results = doc
        .get("results")
        .and_then(|r| r.as_array())
        .ok_or_else(|| PriceError::Parse {
            provider,
            message: "response has no results array".to_string(),
        })?;
    let first = results.first().ok_or_else(|| PriceError::NoPriceFound {
        provider,
        message: format!("no open-box offers for sku {sku}"),
    })?;
    let dollars = first
        .get("prices")
        .and_then(|p| p.get("current"))
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| PriceError::Parse {
            provider,
            message: "offer has no numeric prices.current".to_string(),
        })?;
    let url = first
        .get("links")
        .and_then(|l| l.get("web"))
        .and_then(|u| u.as_str())
        .map(str::to_string);
    let note = first
        .get("grade")
        .and_then(|g| g.as_str())
        .map(|g| format!("open-box grade: {g}"));
    Ok(PriceQuote {
        vendor: "bestbuy".to_string(),
        sku: sku.to_string(),
        price_cents: dollars_to_cents(provider, dollars)?,
        currency: "USD".to_string(),
        fetched_at_unix: now_unix,
        url,
        route: "bestbuy-openbox-api".to_string(),
        condition: Condition::OpenBox,
        note,
    })
}

/// A classified-but-not-queryable vendor: an account-gated B2B
/// programme, a bot-walled aggregator, or a public storefront whose
/// price-element shape is not yet demonstrated. The refusal is a
/// typed value naming the programme and the exact Owner act (or
/// follow-on) that changes it — the same discipline as the
/// credential-gated API stubs.
pub struct ProgrammeStub {
    pub provider: &'static str,
    pub reason: String,
}

impl PriceProvider for ProgrammeStub {
    fn name(&self) -> &'static str {
        self.provider
    }

    fn quote(&self, _part: &Part, _now_unix: i64) -> Result<PriceQuote, PriceError> {
        Err(PriceError::Unavailable {
            provider: self.provider,
            reason: self.reason.clone(),
        })
    }
}

fn programme_stub(provider: &'static str, reason: &str) -> ProgrammeStub {
    ProgrammeStub {
        provider,
        reason: reason.to_string(),
    }
}

/// SHI: account-based custom quotes only (G2's vendor profile:
/// IT hardware, software, and services all "Contact Us").
#[must_use]
pub fn shi_programme_stub() -> ProgrammeStub {
    programme_stub(
        "shi",
        "SHI sells through account-based custom quotes (SHI Online / account team); it \
         publishes no public per-item prices. Owner act: open a SHI business account — \
         contract prices then live behind the account login and are not page-queryable.",
    )
}

/// Zones: quote programme through an account executive.
#[must_use]
pub fn zones_programme_stub() -> ProgrammeStub {
    programme_stub(
        "zones",
        "Zones prices through its account/quote programme (account executive + ZonesConnect \
         portal); public pages carry no per-item contract pricing. Owner act: open a Zones \
         business account — pricing then lives behind the account login.",
    )
}

/// CDW: contract pricing is account-gated; no query route proven.
#[must_use]
pub fn cdw_programme_stub() -> ProgrammeStub {
    programme_stub(
        "cdw",
        "CDW's B2B value is contract pricing behind a CDW account login; the public site \
         carries list prices, but no CDW product page was readable from the census seat, \
         so no query route is proven, and no public price API exists. Owner act: open a \
         CDW business account for contract pricing.",
    )
}

/// Insight: contract/group-purchasing pricing needs an account
/// (Insight Public Sector's own page: "you'll need an online
/// account before you can purchase from a contract").
#[must_use]
pub fn insight_programme_stub() -> ProgrammeStub {
    programme_stub(
        "insight",
        "Insight's contract and group-purchasing pricing requires an online account; \
         public pages carry list prices only. Owner act: open an Insight business \
         account — contract pricing then lives behind the account login.",
    )
}

/// Connection: account-based contract catalogues.
#[must_use]
pub fn connection_programme_stub() -> ProgrammeStub {
    programme_stub(
        "connection",
        "Connection (connection.com / GovConnection) sells B2B pricing through \
         account-based contract catalogues; public pages show list prices and the \
         discounts are account-gated. Owner act: open a Connection business account.",
    )
}

/// B&H B2B: account pricing at sign-in. B&H public list prices
/// are queryable via [`bhphotovideo_provider`]; this stub is only
/// for the programme's account pricing.
#[must_use]
pub fn bh_b2b_stub() -> ProgrammeStub {
    programme_stub(
        "bh-b2b",
        "B&H B2B (incl. EDU/Government) applies account pricing at sign-in; it is not \
         page-queryable. B&H public list prices ARE routed (bhphotovideo page query). \
         Owner act: enrol the business in B&H B2B for account pricing.",
    )
}

/// `PCPartPicker`: measured bot wall, not retried.
#[must_use]
pub fn pcpartpicker_stub() -> ProgrammeStub {
    programme_stub(
        "pcpartpicker",
        "PCPartPicker product pages returned HTTP 403 (access denied) to the census \
         fetch on 2026-12-07 and were not retried; PCPartPicker publishes no public \
         API. Not a route.",
    )
}

/// Apple Certified Refurbished: public prices, extraction shape
/// not yet demonstrated from the census seat.
#[must_use]
pub fn apple_refurbished_stub() -> ProgrammeStub {
    programme_stub(
        "apple-refurbished",
        "Apple Certified Refurbished lists public prices (apple.com/shop/refurbished, \
         1-year Apple warranty, AppleCare-eligible), but the storefront's price-element \
         shape was not demonstrated from the census seat. No account is needed; the gap \
         is extraction evidence. Follow-on: a recorded-fixture parser tranche.",
    )
}

/// Lenovo Outlet / Certified Refurbished: public prices,
/// extraction shape not yet demonstrated from the census seat.
#[must_use]
pub fn lenovo_outlet_stub() -> ProgrammeStub {
    programme_stub(
        "lenovo-outlet",
        "Lenovo Outlet / Lenovo Certified Refurbished lists public prices (1-year \
         warranty, 80%+ battery guarantee), but the JS storefront's price-element shape \
         was not demonstrated from the census seat. Follow-on: a recorded-fixture \
         parser tranche.",
    )
}

/// Dell Outlet (dell.com): public certified-refurbished prices;
/// the routed Dell channel this tranche is the off-lease
/// dellrefurbished.com store ([`dell_refurbished_provider`]).
#[must_use]
pub fn dell_outlet_stub() -> ProgrammeStub {
    programme_stub(
        "dell-outlet",
        "Dell Outlet (dell.com) lists public certified-refurbished prices with the same \
         warranty as new systems, but its JS storefront's price-element shape was not \
         demonstrated from the census seat. The off-lease Dell Refurbished store IS \
         routed (dell-refurbished). Follow-on: a recorded-fixture parser tranche.",
    )
}

/// Live HTTP transport (ureq). Constructed only by the surface
/// binaries; the core test suite never enables the feature.
#[cfg(feature = "live-http")]
pub struct UreqTransport;

#[cfg(feature = "live-http")]
impl HttpTransport for UreqTransport {
    fn get(&self, url: &str) -> Result<String, PriceError> {
        // The URL carries the Best Buy key as a query parameter (the
        // vendor's documented scheme); it is never logged here.
        let mut response = ureq::get(url).call().map_err(|e| PriceError::Transport {
            provider: "http",
            message: e.to_string(),
        })?;
        response
            .body_mut()
            .read_to_string()
            .map_err(|e| PriceError::Transport {
                provider: "http",
                message: e.to_string(),
            })
    }
}
