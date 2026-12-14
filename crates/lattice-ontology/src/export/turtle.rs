//! The Turtle that the OWL and SHACL exports share. Each export decides what to state. These functions
//! write it, so that a name, a literal, or a list is written one way in every export.

/// The text being written, and the namespace that the names of the design are written in.
pub(super) struct Turtle<'a> {
    pub(super) namespace: &'a str,
    pub(super) out: String,
}

impl Turtle<'_> {
    /// The term for a name of the design: a prefixed name when the name is simple, and a full address
    /// otherwise.
    pub(super) fn term(&self, local: &str) -> String {
        if is_prefixed_name(local) {
            format!(":{local}")
        } else {
            format!("<{}{local}>", self.namespace)
        }
    }

    /// A declared identity when one exists, or the name derived from the namespace.
    pub(super) fn identity_term(&self, local: &str, iri: Option<&str>) -> String {
        iri.map_or_else(|| self.term(local), |iri| format!("<{iri}>"))
    }

    /// The term for one value of an enum. The value is percent-encoded, so any text names an individual.
    pub(super) fn individual(&self, enum_name: &str, value: &str) -> String {
        self.term(&format!("{enum_name}.{}", percent_encode(value)))
    }

    pub(super) fn individual_with_iri(
        &self,
        enum_name: &str,
        value: &str,
        iri: Option<&str>,
    ) -> String {
        iri.map_or_else(
            || self.individual(enum_name, value),
            |iri| format!("<{iri}>"),
        )
    }

    /// Writes one subject with its statements. The first statement shares the subject's line, and each
    /// later statement is indented under it.
    pub(super) fn block(&mut self, subject: &str, statements: &[(&str, Vec<String>)]) {
        self.out.push_str(subject);
        for (index, (predicate, objects)) in statements.iter().enumerate() {
            self.out.push_str(if index == 0 { " " } else { " ;\n    " });
            self.out.push_str(predicate);
            self.out.push(' ');
            self.out.push_str(&objects.join(", "));
        }
        self.out.push_str(" .\n\n");
    }

    /// The text written, without the blank lines at its end, so that it ends with one line break.
    pub(super) fn into_text(self) -> String {
        let mut text = self.out;
        while text.ends_with("\n\n") {
            text.pop();
        }
        text
    }
}

/// The XSD type for a scalar type of the design. Any other name is written as a plain string.
pub(super) fn xsd_type(ty: &str) -> &'static str {
    match ty {
        "integer" => "xsd:integer",
        "decimal" => "xsd:decimal",
        "boolean" => "xsd:boolean",
        "date" => "xsd:date",
        "datetime" => "xsd:dateTime",
        _ => "xsd:string",
    }
}

/// A Turtle string literal. Quotes, backslashes, line breaks, tabs, and other control characters are
/// escaped, and other text is written as it is.
pub(super) fn literal(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The text with every byte except letters, digits, and `-._~` written as a percent escape.
pub(super) fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Whether a name can be written as a prefixed name, `:name`. It starts with a letter or an underscore,
/// holds letters, digits, underscores, hyphens, and dots, and does not end in a dot.
fn is_prefixed_name(name: &str) -> bool {
    let starts_well = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    starts_well
        && !name.ends_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::{is_prefixed_name, literal, percent_encode};

    #[test]
    fn literals_escape_what_turtle_needs() {
        assert_eq!(literal("say \"hi\""), "\"say \\\"hi\\\"\"");
        assert_eq!(literal("back\\slash"), "\"back\\\\slash\"");
        assert_eq!(literal("a\nb\tc\rd"), "\"a\\nb\\tc\\rd\"");
        assert_eq!(literal("bell\u{7}"), "\"bell\\u0007\"");
        assert_eq!(literal("café"), "\"café\"");
    }

    #[test]
    fn values_are_percent_encoded_except_plain_characters() {
        assert_eq!(percent_encode("pending"), "pending");
        assert_eq!(percent_encode("say \"hi\""), "say%20%22hi%22");
        assert_eq!(percent_encode("café"), "caf%C3%A9");
        assert_eq!(percent_encode("v1.0_~-"), "v1.0_~-");
    }

    #[test]
    fn only_simple_names_are_prefixed() {
        assert!(is_prefixed_name("Customer.name"));
        assert!(is_prefixed_name("_private"));
        assert!(!is_prefixed_name("1st"));
        assert!(!is_prefixed_name("-x"));
        assert!(!is_prefixed_name("end."));
        assert!(!is_prefixed_name("a b"));
    }
}
