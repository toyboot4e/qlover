use test_strategy::proptest;

use crate::model::formatting::number::format_number;

#[proptest]
fn integers_get_separators_that_do_not_change_them(n: i64) {
    let amount = format_number(&n.to_string()).unwrap();
    assert_eq!(amount.replace(',', ""), n.to_string());
    let groups = amount.trim_start_matches('-').split(',');
    assert!(groups.skip(1).all(|g| g.len() == 3));
}

#[test]
fn other_numbers_get_two_decimals() {
    for (number, amount) in [
        ("3.5", Some("3.50")),
        ("-1234.567", Some("-1,234.57")),
        ("1_000", Some("1,000")),
        ("1__000", None),
        ("-0", Some("0")),
        ("cat", None),
    ] {
        assert_eq!(format_number(number).as_deref(), amount, "{number}");
    }
}
