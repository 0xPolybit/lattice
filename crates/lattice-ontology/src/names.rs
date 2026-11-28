//! Naming rules, and the helpers that turn a bad name into a suggestion.

/// Names the record format uses for itself. A schema may not use them for attributes or relations.
pub const RESERVED: [&str; 5] = ["id", "op", "at", "source", "class"];

/// Class and enum names: CamelCase, starting with a capital letter, such as `CustomerOrder`.
pub fn is_camel_case(name: &str) -> bool {
    matches!(name.chars().next(), Some(c) if c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Attribute, relation, and enum-value names: snake_case, such as `placed_at`.
pub fn is_snake_case(name: &str) -> bool {
    matches!(name.chars().next(), Some(c) if c.is_ascii_lowercase())
        && !name.ends_with('_')
        && !name.contains("__")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The top-level `name`: lowercase letters, digits, and hyphens, such as `shop` or `shop-2`.
pub fn is_package_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name)
}

/// Turns a name into CamelCase by capitalising each word: `customer_order` becomes `CustomerOrder`.
pub fn to_camel_case(name: &str) -> String {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

/// Turns a name into snake_case: `placedAt` becomes `placed_at`, and `Order-Status` becomes
/// `order_status`.
pub fn to_snake_case(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_ascii_alphanumeric() {
            if c.is_ascii_uppercase() && i > 0 && !out.is_empty() && !out.ends_with('_') {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

/// The candidate closest to `name`, if it is near enough to be a likely typo. Case is ignored.
pub fn closest<'a>(name: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let wanted = name.to_ascii_lowercase();
    let limit = (wanted.chars().count() / 3).max(1);
    let mut best: Option<(usize, &'a str)> = None;
    for candidate in candidates {
        let d = distance(&wanted, &candidate.to_ascii_lowercase());
        if d <= limit && best.is_none_or(|(b, _)| d < b) {
            best = Some((d, candidate));
        }
    }
    best.map(|(_, candidate)| candidate)
}

/// The number of single-character edits that turn `a` into `b` (the Levenshtein distance).
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1; b.len() + 1];
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != *cb);
            let insertion = previous[j + 1] + 1;
            let deletion = current[j] + 1;
            current[j + 1] = substitution.min(insertion).min(deletion);
        }
        previous = current;
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_conventions() {
        assert!(is_camel_case("CustomerOrder"));
        assert!(!is_camel_case("customer"));
        assert!(!is_camel_case("Customer_order"));
        assert!(is_snake_case("placed_at"));
        assert!(!is_snake_case("placedAt"));
        assert!(!is_snake_case("_x"));
        assert!(is_package_name("shop-2"));
        assert!(!is_package_name("Shop"));
    }

    #[test]
    fn suggestions_are_in_the_right_style() {
        assert_eq!(to_camel_case("customer_order"), "CustomerOrder");
        assert_eq!(to_snake_case("placedAt"), "placed_at");
        assert_eq!(to_snake_case("Order-Status"), "order_status");
    }

    #[test]
    fn closest_finds_a_likely_typo_only() {
        assert_eq!(
            closest("Custmer", ["Customer", "Product"]),
            Some("Customer")
        );
        assert_eq!(closest("Zebra", ["Customer", "Product"]), None);
    }
}
