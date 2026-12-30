use crate::translation::Macro;

#[test]
fn old_macro_aliases_run_the_macros_of_their_names() {
    for (alias, name) in [
        ("{*}", "=retro_toggle_asterisk"),
        ("{*!}", "=retro_delete_space"),
        ("{*?}", "=retro_insert_space"),
        ("{*+}", "=repeat_last_stroke"),
    ] {
        assert!(Macro::parse(alias).is_some());
        assert_eq!(Macro::parse(alias), Macro::parse(name));
    }
}
