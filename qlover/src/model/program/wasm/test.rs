use proptest::prelude::*;
use serde_json::{Map, Value, json};
use test_strategy::proptest;

use super::{ABI, ProgramError, WasmProgram};
use crate::model::{
    dictionary::Outline,
    program::{Program, RenderRequest, StrokeReply, StrokeRequest},
};

/// Module that answers a stroke with its request as the state, after the code `$before` runs.
fn module(abi: i32, before: &str, more: &str) -> Vec<u8> {
    let text = format!(
        r#"(module
            (memory (export "memory") 2)
            (global $calls (mut i32) (i32.const 0))
            (data (i32.const 0) "{{\"output\":\"a\",\"state\":")
            (func (export "qlover_abi") (result i32) (i32.const {abi}))
            (func (export "qlover_alloc") (param i32) (result i32) (i32.const 22))
            (func (export "qlover_translate") (param $at i32) (param $size i32) (result i64)
                (global.set $calls (i32.add (global.get $calls) (i32.const 1)))
                {before}
                (i32.store8 (i32.add (local.get $at) (local.get $size)) (i32.const 125))
                (i64.extend_i32_u (i32.add (local.get $size) (i32.const 23))))
            {more})"#
    );
    wat::parse_str(text).unwrap()
}

fn load(module: &[u8]) -> Result<WasmProgram, ProgramError> {
    WasmProgram::new(module, Map::new())
}

fn request(stroke: &str) -> StrokeRequest {
    StrokeRequest {
        stroke: stroke.to_owned(),
        state: Value::Null,
        continues: false,
        undoable: false,
        mode: Value::Null,
    }
}

/// Checks that a program gets each request as it is, with the options.
#[proptest]
fn requests_and_replies_pass_unchanged(
    stroke: String,
    state: String,
    #[strategy(any::<i64>().prop_map(|n| json!([n, null, { "a": n }])))] mode: Value,
    flags: [bool; 2],
    option: String,
) {
    let options = Map::from_iter([("option".to_owned(), json!(option))]);
    let program = WasmProgram::new(&module(ABI, "", ""), options.clone()).unwrap();
    let request = StrokeRequest {
        stroke,
        state: json!(state),
        continues: flags[0],
        undoable: flags[1],
        mode,
    };
    for _ in 0..2 {
        let reply = program.translate(&request).unwrap();
        prop_assert_eq!(reply.output.as_deref(), Some("a"));
        prop_assert_eq!(&reply.state["options"], &json!(options));
        let echoed = serde_json::from_value::<StrokeRequest>(reply.state).unwrap();
        prop_assert_eq!(&echoed, &request);
    }
}

#[test]
fn functions_that_are_not_exported_have_no_answer() {
    let program = load(&module(ABI, "", "")).unwrap();
    let render = RenderRequest {
        text: "a".to_owned(),
        mode: Value::Null,
        end: true,
    };
    assert_eq!(program.render(&render), None);
    assert!(program.look_up("a").is_empty());
}

#[test]
fn outlines_are_strings() {
    let look_up = r#"
        (data (i32.const 70000) "[\"KA-/SI-\"]")
        (func (export "qlover_look_up") (param i32 i32) (result i64)
            (i64.or (i64.shl (i64.const 70000) (i64.const 32)) (i64.const 11)))"#;
    let program = load(&module(ABI, "", look_up)).unwrap();
    let outline = Outline(vec!["KA-".to_owned(), "SI-".to_owned()]);
    assert_eq!(program.look_up("かし"), [outline]);
}

/// Checks that a call that fails, or never ends, has no answer, and that the next one works.
#[test]
fn a_failed_call_does_not_break_the_next_one() {
    let failures = [
        "(unreachable)",
        "(loop (br 0))",
        "(return (i64.const -1))",
        "(return (i64.const 1))",
        "(return (i64.const 0))",
        "(drop (i32.load (i32.const -1)))",
    ];
    for failure in failures {
        // The stroke `b` is at the same address in every request.
        let fail_on_b = format!(
            "(if (i32.eq (i32.load8_u (i32.add (local.get $at) (i32.const 11))) (i32.const 98)) (then {failure}))"
        );
        let program = load(&module(ABI, &fail_on_b, "")).unwrap();
        assert_eq!(program.translate(&request("b")), None, "{failure}");
        assert!(program.translate(&request("a")).is_some(), "{failure}");
    }
}

#[test]
fn a_program_can_have_no_answer() {
    let null = r#"(return (i64.or (i64.shl (i64.const 70000) (i64.const 32)) (i64.const 4)))"#;
    let data = r#"(data (i32.const 70000) "null")"#;
    let program = load(&module(ABI, null, data)).unwrap();
    assert_eq!(program.translate(&request("a")), None);
}

#[test]
fn programs_that_cannot_run_are_errors() {
    let other = load(&module(ABI + 1, "", "")).unwrap_err();
    assert!(matches!(other, ProgramError::Abi { found } if found == ABI + 1));

    let import = r#"(module (import "env" "read" (func)))"#;
    let wrong_type = r#"(func (export "qlover_render") (result i32) (i32.const 0))"#;
    let huge = "(memory $huge 2000)";
    let broken = [
        b"not a module".to_vec(),
        wat::parse_str("(module)").unwrap(),
        wat::parse_str(import).unwrap(),
        module(ABI, "", wrong_type),
        wat::parse_str(format!("(module {huge})")).unwrap(),
    ];
    for module in broken {
        assert!(matches!(load(&module), Err(ProgramError::Module(_))));
    }
}

#[test]
fn unknown_fields_of_a_reply_are_errors() {
    assert!(serde_json::from_str::<StrokeReply>(r#"{"ouput": "a"}"#).is_err());
}
