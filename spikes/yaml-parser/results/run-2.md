saphyr 0.4.1 (event API from saphyr-parser 0.4.1); yaml-rust2 0.13.2; MAX_DEPTH = 64

| Check | Required | Candidate | Result | Detail |
|---|---|---|---|---|
| E1-shop-facts | yes | saphyr | PASS | all 14 expected values hold |
| E1-shop-facts | yes | yaml-rust2 | PASS | all 14 expected values hold |
| E2-crlf-same | yes | saphyr | PASS | 103 positions identical; values correct |
| E2-crlf-same | yes | yaml-rust2 | PASS | 103 positions identical; values correct |
| E3-position-typo | yes | saphyr | PASS | 'Custmer' reported at 30:22 (expected 30:22) |
| E3-position-typo | yes | yaml-rust2 | PASS | 'Custmer' reported at 30:22 (expected 30:22) |
| E3b-key-positions | yes | saphyr | PASS | key 'version' at 2:1 and key 'customer' reported exactly |
| E3b-key-positions | yes | yaml-rust2 | PASS | key 'version' at 2:1 and key 'customer' reported exactly |
| E4-syntax-error-line | yes | saphyr | PASS | error at 7:6: while parsing a block mapping, did not find expected key |
| E4-syntax-error-line | yes | yaml-rust2 | PASS | error at 7:11: while parsing a block mapping, did not find expected key |
| E5-duplicate-key | yes | saphyr | PASS | duplicate reported at 8:7: duplicate key 'name' in this mapping |
| E5-duplicate-key | yes | yaml-rust2 | PASS | duplicate reported at 8:7: duplicate key 'name' in this mapping |
| E6-depth-limit | yes | saphyr | PASS | 64 accepted; 65 rejected at 1:65; 100000 levels rejected at 1:256: recursion limit exceeded; no crash |
| E6-depth-limit | yes | yaml-rust2 | PASS | 64 accepted; 65 rejected at 1:65; 100000 levels rejected at 1:256: recursion limit exceeded; no crash |
| E7-anchor-alias-rejected | yes | saphyr | PASS | small case rejected (1:4 anchors are not allowed in ontology files); 9^6 bomb rejected in 0 ms without expanding |
| E7-anchor-alias-rejected | yes | yaml-rust2 | PASS | small case rejected (1:7 anchors are not allowed in ontology files); 9^6 bomb rejected in 0 ms without expanding |
| E8-bom-policy | yes | saphyr | PASS | BOM removed first; all 14 expected values hold; library keeps BOM in first key: Some(false) |
| E8-bom-policy | yes | yaml-rust2 | PASS | BOM removed first; all 14 expected values hold; library keeps BOM in first key: Some(true) |
| E9-events-depth-100000-nolimit | info | saphyr | INFO | scanner error at 1:256: recursion limit exceeded |
| E9-events-depth-100000-nolimit | info | yaml-rust2 | INFO | scanner error at 1:256: recursion limit exceeded |
| L1-loader-duplicates | info | saphyr | INFO | loader rejects duplicate keys: duplicated key in mapping at 8:7 |
| L1-loader-duplicates | info | yaml-rust2 | INFO | loader error: String("name"): duplicated key in mapping at 8:27 |
| L2-loader-alias-bomb | info | saphyr | INFO | rejected by the loader after 13 ms: alias expansion exceeded the maximum node budget (possible billion-laughs attack) |
| L2-loader-alias-bomb | info | yaml-rust2 | INFO | expanded to 672604 nodes in 129 ms (no limit) |
| L3-loader-depth-1000 | info | saphyr | INFO | loader error at 1000 levels: recursion limit exceeded |
| L3-loader-depth-1000 | info | yaml-rust2 | INFO | loader error at 1000 levels: recursion limit exceeded |
| L3-loader-depth-10000 | info | saphyr | INFO | loader error at 10000 levels: recursion limit exceeded |
| L3-loader-depth-10000 | info | yaml-rust2 | INFO | loader error at 10000 levels: recursion limit exceeded |
| L3-loader-depth-100000 | info | saphyr | INFO | loader error at 100000 levels: recursion limit exceeded |
| L3-loader-depth-100000 | info | yaml-rust2 | INFO | loader error at 100000 levels: recursion limit exceeded |
| L4-loader-typing | info | saphyr | INFO | Some(Mapping({Value(String("flag_true")): Value(Boolean(true)), Value(String("flag_false")): Value(Boolean(false)), Value(String("word_no")): Value(String("no")), Value(String("word_on")): Value(String("on")), Value(String("nothing")): Value(Null), Value(String("decimal_value")): Value(FloatingPoint(1.1)), Value(String("version_text")): Value(String("0.1.0")), Value(String("name_unicode")): Value(String("Café"))})) |
| L4-loader-typing | info | yaml-rust2 | INFO | Some(Hash({String("flag_true"): Boolean(true), String("flag_false"): Boolean(false), String("word_no"): String("no"), String("word_on"): String("on"), String("nothing"): Null, String("decimal_value"): Real("1.10"), String("version_text"): String("0.1.0"), String("name_unicode"): String("Café")})) |
| L5-loader-tab-indent | info | saphyr | INFO | loader: error at 4:2: tabs disallowed within this context (block indentation); reader: error at 4:2: tabs disallowed within this context (block indentation) |
| L5-loader-tab-indent | info | yaml-rust2 | INFO | loader: error at 4:2: tabs disallowed within this context (block indentation); reader: error at 4:2: tabs disallowed within this context (block indentation) |
