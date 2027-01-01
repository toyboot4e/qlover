use std::{borrow::Cow, env, fs, path::PathBuf};

use jsonschema::Validator;
use proptest::{prelude::*, sample::Index};
use regex::Regex;
use schemars::{JsonSchema, Schema, SchemaGenerator, generate::SchemaSettings, json_schema};
use serde_json::{Value, json};
use test_strategy::proptest;

use super::{CONFIG_LINE, split_line};
use crate::{
    config::{
        Config, ConfigFile, DictionaryConfig, DictionarySource,
        action::ActionConfig,
        plugin::{PluginError, PluginFile},
    },
    model::{
        board::file::{BoardFile, BoardFileError, DrawnKeyboard},
        systems::{data::SystemFile, test::ENGLISH_TOML},
    },
};

/// Folder of the schemas in their public URLs.
const URL: &str = "https://raw.githubusercontent.com/toyboot4e/qlover/main/schema";

impl JsonSchema for DictionarySource {
    fn schema_name() -> Cow<'static, str> {
        "DictionarySource".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "Path of a file, `system:<path>` for one of the system, `plugin:<plugin>/<name>` for one of a plugin, `builtin:numbers` or `builtin:empty`.",
            "type": "string",
        })
    }
}

impl JsonSchema for ActionConfig {
    fn schema_name() -> Cow<'static, str> {
        "ActionConfig".into()
    }

    fn json_schema(_: &mut SchemaGenerator) -> Schema {
        let platforms = |value: Value| {
            json!({
                "type": "object",
                "properties": { "linux": value, "windows": value, "macos": value },
                "additionalProperties": false,
            })
        };
        let keys = json!({
            "description": "Keys to tap, as a key combination such as `control(c)`.",
            "type": "string",
        });
        let command = json!({
            "description": "Program and its arguments, run without a shell.",
            "type": "array",
            "items": { "type": "string" },
            "minItems": 1,
        });
        json_schema!({
            "description": "What `{@name}` does: keys, keys of each platform, or `run` a program, which only the configuration of the user can do.",
            "anyOf": [
                keys,
                platforms(keys.clone()),
                {
                    "type": "object",
                    "properties": { "run": { "anyOf": [command, platforms(command.clone())] } },
                    "required": ["run"],
                    "additionalProperties": false,
                },
            ],
        })
    }
}

impl JsonSchema for DictionaryConfig {
    fn schema_name() -> Cow<'static, str> {
        "DictionaryConfig".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        let source = generator.subschema_for::<DictionarySource>();
        json_schema!({
            "description": "Dictionary, or a table of its `path` and whether it is `enabled`.",
            "anyOf": [
                source,
                {
                    "type": "object",
                    "properties": {
                        "path": source,
                        "enabled": {
                            "description": "Whether the dictionary translates.",
                            "type": "boolean",
                            "default": true,
                        },
                    },
                    "required": ["path"],
                    "additionalProperties": false,
                },
            ],
        })
    }
}

/// File format with a schema.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Config,
    Plugin,
    System,
    Board,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Config, Self::Plugin, Self::System, Self::Board];

    /// Returns the name of the schema file.
    fn file(self) -> &'static str {
        match self {
            Self::Config => "config.json",
            Self::Plugin => "plugin.json",
            Self::System => "system.json",
            Self::Board => "board.json",
        }
    }

    /// Generates the schema from the type that reads the file.
    fn schema(self) -> Value {
        // Taplo does not read newer drafts.
        let generator = SchemaSettings::draft07().into_generator();
        let (title, schema) = match self {
            Self::Config => (
                "Qlover configuration",
                generator.into_root_schema_for::<ConfigFile>(),
            ),
            Self::Plugin => (
                "Qlover plugin",
                generator.into_root_schema_for::<PluginFile>(),
            ),
            Self::System => (
                "Qlover steno system",
                generator.into_root_schema_for::<SystemFile>(),
            ),
            Self::Board => (
                "Qlover keyboard display",
                generator.into_root_schema_for::<BoardFile>(),
            ),
        };
        let mut schema = schema.to_value();
        clean(&mut schema);
        schema["$id"] = json!(format!("{URL}/{}", self.file()));
        schema["title"] = json!(title);
        schema
    }

    /// Returns whether qlover reads the text, but for what a schema cannot tell.
    fn reads(self, text: &str) -> bool {
        match self {
            Self::Config => toml::from_str::<ConfigFile>(text).is_ok(),
            // A schema cannot tell the names of keys.
            Self::Plugin => matches!(
                PluginFile::from_toml(text),
                Ok(_) | Err(PluginError::Keys { .. })
            ),
            Self::Board => matches!(
                DrawnKeyboard::from_toml(text),
                Ok(_) | Err(BoardFileError::Key(_))
            ),
            Self::System => toml::from_str::<SystemFile>(text).is_ok(),
        }
    }

    /// Returns a valid file with as many of the fields as possible.
    fn example(self) -> toml::Value {
        let text = match self {
            Self::Config => toml_blocks("config.md").remove(0),
            Self::Plugin => toml_blocks("plugins.md")
                .into_iter()
                .find(|text| text.contains("[sources."))
                .unwrap(),
            Self::Board => "name = \"A\"\nmachine = \"plover-hid\"\nrows = [{ x = 0, y = 0.5, width = 1.25, height = 2, optional = true, keys = \"S1- _\" }]".to_owned(),
            Self::System => {
                let program = "program = \"a.wasm\"\nprogram_options = { mode = \"a\" }\n";
                let affixes =
                    "[affix_keys]\nprefixes = { \"\" = \"\" }\nsuffixes = { \"-S\" = \"{^}s\" }\n";
                format!("{program}{ENGLISH_TOML}\n{affixes}")
            }
        };
        toml::from_str(&text).unwrap()
    }
}

/// Returns a path in the repository.
fn repository(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(path)
}

/// Returns the TOML code blocks of a file in `docs`.
fn toml_blocks(file: &str) -> Vec<String> {
    let text = fs::read_to_string(repository("docs").join(file)).unwrap();
    text.replace("\r\n", "\n")
        .split("```toml\n")
        .skip(1)
        .map(|block| block.split("```").next().unwrap().to_owned())
        .collect()
}

/// Drops what editors do not know: links of rustdoc, integer types of Rust and `null`.
fn clean(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(text)) = map.get_mut("description") {
                let link = Regex::new(r"\[([^\]]+)\](\([^)]*\))?").unwrap();
                *text = link.replace_all(text, "$1").into_owned();
            }
            let format = map.get("format").and_then(Value::as_str);
            if format.is_some_and(|format| format.starts_with("uint") || format == "double") {
                map.remove("format");
            }
            if map.get("default") == Some(&Value::Null) {
                map.remove("default");
            }
            if let Some(Value::Array(types)) = map.get_mut("type") {
                types.retain(|t| t != "null");
                if let [only] = &types[..] {
                    let only = only.clone();
                    map.insert("type".to_owned(), only);
                }
            }
            map.values_mut().for_each(clean);
        }
        Value::Array(values) => values.iter_mut().for_each(clean),
        _ => {}
    }
}

/// Changes a value somewhere in a TOML file, or adds or removes a key.
fn mutate(value: &mut toml::Value, path: &[Index], new: Option<toml::Value>) {
    let is_table = value.is_table();
    let Some((index, path)) = path.split_first() else {
        // serde reads a table from an array of its fields too, which no one writes.
        if let Some(new) = new
            && !(is_table && new.is_array())
        {
            *value = new;
        }
        return;
    };
    match value {
        toml::Value::Table(table) => {
            let mut keys = table.keys().cloned().collect::<Vec<_>>();
            keys.push("typo".to_owned());
            let key = index.get(&keys);
            match (table.get_mut(key), new) {
                (Some(_), None) if path.is_empty() => {
                    table.remove(key);
                }
                (Some(value), new) => mutate(value, path, new),
                (None, Some(new)) if !new.is_array() => {
                    table.insert(key.clone(), new);
                }
                (None, _) => {}
            }
        }
        toml::Value::Array(array) if !array.is_empty() => {
            let index = index.index(array.len());
            mutate(&mut array[index], path, new);
        }
        value => mutate(value, &[], new),
    }
}

fn values() -> impl Strategy<Value = toml::Value> {
    let words = [
        "",
        "word",
        "before",
        "dark",
        "keyboard",
        "gemini-pr",
        "all-keys-up",
        "uni-v4",
    ];
    prop_oneof![
        prop::sample::select(words.to_vec()).prop_map(toml::Value::from),
        prop::sample::select(vec![-1_i64, 0, 1, 2, i64::MAX]).prop_map(toml::Value::from),
        any::<bool>().prop_map(toml::Value::from),
        Just(toml::Value::from(1.5)),
        Just(toml::Value::Array(vec![])),
        Just(toml::Value::from(vec!["word"])),
        Just(toml::Value::Table(toml::Table::new())),
        any::<bool>().prop_map(|enabled| {
            toml::Value::Table(toml::toml! { path = "a.json" enabled = enabled })
        }),
    ]
}

/// Checks the schemas in the repository, or writes them if `UPDATE_SCHEMA` is set.
#[test]
fn schemas_are_current() {
    for kind in Kind::ALL {
        let path = repository("schema").join(kind.file());
        let schema = serde_json::to_string_pretty(&kind.schema()).unwrap() + "\n";
        if env::var_os("UPDATE_SCHEMA").is_some() {
            fs::write(&path, &schema).unwrap();
        }
        let written = fs::read_to_string(&path).unwrap_or_default();
        assert!(
            written == schema,
            "{} is out of date: run `just schema`",
            path.display()
        );
    }
}

#[test]
fn schemas_accept_the_examples() {
    for kind in Kind::ALL {
        let validator = jsonschema::validator_for(&kind.schema()).unwrap();
        let example = serde_json::to_value(kind.example()).unwrap();
        let errors = validator.iter_errors(&example).map(|e| e.to_string());
        assert_eq!(errors.collect::<Vec<_>>(), Vec::<String>::new(), "{kind:?}");
    }
}

#[test]
fn the_schema_accepts_the_builtin_boards() {
    let validator = jsonschema::validator_for(&Kind::Board.schema()).unwrap();
    let dir = repository("qlover/src/model/board");
    let files = fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path());
    let files = files.filter(|path| path.extension().is_some_and(|e| e == "toml"));
    let mut count = 0;
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        let schema = split_line(&text)
            .0
            .trim_start_matches("#:schema ")
            .trim_end();
        assert!(dir.join(schema).is_file(), "{}: {schema:?}", path.display());
        let file = serde_json::to_value(toml::from_str::<toml::Value>(&text).unwrap()).unwrap();
        let errors = validator.iter_errors(&file).map(|e| e.to_string());
        let errors = errors.collect::<Vec<_>>();
        assert!(errors.is_empty(), "{}: {errors:?}", path.display());
        count += 1;
    }
    assert!(count > 0);
}

/// Checks that a schema accepts a file with a change exactly if qlover reads it.
#[proptest]
fn schemas_agree_with_the_readers(
    #[strategy(prop::sample::select(Kind::ALL.to_vec()))] kind: Kind,
    #[strategy(prop::collection::vec(any::<Index>(), 1..5))] path: Vec<Index>,
    #[strategy(prop::option::weighted(0.8, values()))] new: Option<toml::Value>,
) {
    thread_local! {
        static VALIDATORS: [Validator; 4] =
            Kind::ALL.map(|kind| jsonschema::validator_for(&kind.schema()).unwrap());
    }
    let mut file = kind.example();
    mutate(&mut file, &path, new);
    let text = toml::to_string(&file).unwrap();
    let json = serde_json::to_value(&file).unwrap();
    let accepts = VALIDATORS.with(|validators| {
        let index = Kind::ALL.iter().position(|k| *k == kind).unwrap();
        validators[index].is_valid(&json)
    });
    prop_assert_eq!(accepts, kind.reads(&text), "{}", text);
}

#[test]
fn a_new_file_names_the_schema() {
    assert_eq!(
        CONFIG_LINE,
        format!("#:schema {URL}/{}\n", Kind::Config.file())
    );
    let dir = tempfile::tempdir().unwrap();
    let mut config = Config::load_dir(dir.path()).unwrap();
    config.add_profile("a", None).unwrap();
    let text = fs::read_to_string(config.path()).unwrap();
    assert_eq!(split_line(&text).0, CONFIG_LINE);
}

/// Checks that edits of the profiles leave the line of the schema at the top, and add none.
#[proptest]
fn edits_keep_the_schema_line(
    has_line: bool,
    #[strategy(prop::collection::vec((0..4_u8, 0..3_usize, 0..3_usize), 1..6))] edits: Vec<(
        u8,
        usize,
        usize,
    )>,
) {
    let line = if has_line { "#:schema ./my.json\n" } else { "" };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let text = "[profiles.a]\n\n# Second.\n[profiles.b]\n\n[profiles.c]\n";
    fs::write(&path, format!("{line}{text}")).unwrap();
    let mut config = Config::load(Some(&path)).unwrap();
    let names = ["a", "b", "c"];
    for (edit, i, j) in edits {
        // Some edits fail, as for a profile that is gone, and must leave the file alone.
        let _ = match edit {
            0 => config.remove_profile(names[i]),
            1 => config.rename_profile(names[i], names[j]),
            2 => config.move_profile(names[i], j),
            _ => config.add_profile(names[i], Some(names[j])),
        };
        let text = fs::read_to_string(&path).unwrap();
        prop_assert_eq!(split_line(&text).0, line);
        prop_assert_eq!(text.matches("#:schema").count(), usize::from(has_line));
    }
}
