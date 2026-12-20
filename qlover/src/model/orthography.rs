//! Spelling of words with suffixes, as in `artistic` with `ly` making `artistically`, by the
//! English orthography rules of Plover.
//!
//! Plover checks the candidates of the rules against a word list, which qlover does not ship. It
//! takes the first rule that matches instead, as Plover does without the list.

#[cfg(test)]
mod test;

use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};

/// Orthography rules of Plover's English system: patterns over `<word> ^ <suffix>` and their
/// replacements, tried in order.
///
/// Plover writes the soft `ch` rule with a lookbehind, `(?<![gin]a)r`, which is spelled out here
/// without one.
#[rustfmt::skip]
const ENGLISH_RULES: &[(&str, &str)] = &[
    // == +ly ==
    // artistic + ly = artistically
    (r"^(.*[aeiou]c) \^ ly$", "${1}ally"),
    // humble + ly = humbly (*humblely)
    // questionable +ly = questionably
    // triple +ly = triply
    (r"^(.+[aeioubmnp])le \^ ly$", "${1}ly"),
    // == +ry ==
    // statute + ry = statutory
    (r"^(.*t)e \^ (ry|ary)$", "${1}ory"),
    // confirm +tory = confirmatory (*confirmtory)
    (r"^(.+)m \^ tor(y|ily)$", "${1}mator${2}"),
    // supervise +ary = supervisory (*supervisary)
    (r"^(.+)se \^ ar(y|ies)$", "${1}sor${2}"),
    // == t +cy ==
    // frequent + cy = frequency (tcy/tecy removal)
    (r"^(.*[naeiou])te? \^ cy$", "${1}cy"),
    // == +s ==
    // establish + s = establishes (sibilant pluralization)
    (r"^(.*(?:s|sh|x|z|zh)) \^ s$", "${1}es"),
    // speech + s = speeches (soft ch pluralization)
    (r"^((?:.*(?:oa|ea|i|ee|oo|au|ou|l|n|t)|(?:.*[^a])?r|(?:.*[^gin])?ar)ch) \^ s$", "${1}es"),
    // cherry + s = cherries (consonant + y pluralization)
    (r"^(.+[bcdfghjklmnpqrstvwxz])y \^ s$", "${1}ies"),
    // == y ==
    // die+ing = dying
    (r"^(.+)ie \^ ing$", "${1}ying"),
    // metallurgy + ist = metallurgist
    (r"^(.+[cdfghlmnpr])y \^ ist$", "${1}ist"),
    // beauty + ful = beautiful (y -> i)
    (r"^(.+[bcdfghjklmnpqrstvwxz])y \^ ([a-hj-xz].*)$", "${1}i${2}"),
    // == +en ==
    // write + en = written
    (r"^(.+)te \^ en$", "${1}tten"),
    // Minessota +en = Minessotan (*Minessotaen)
    (r"^(.+[ae]) \^ e(n|ns)$", "${1}${2}"),
    // == +ial ==
    // ceremony +ial = ceremonial (*ceremonyial)
    (r"^(.+)y \^ (ial|ially)$", "${1}${2}"),
    // == +if ==
    // spaghetti +ification = spaghettification (*spaghettiification)
    // pretty +ify = prettify (*prettyify)
    (r"^(.+i) \^ if(y|ying|ied|ies|ication|ications)$", "${1}f${2}"),
    (r"^(.*[^aeiou])y \^ if(y|ying|ied|ies|ication|ications)$", "${1}if${2}"),
    // == +ical ==
    // fantastic +ical = fantastical (*fantasticcal)
    (r"^(.+)ic \^ (ical|ically)$", "${1}${2}"),
    // epistomology +ical = epistomological
    (r"^(.+)ology \^ ic(al|ally)$", "${1}ologic${2}"),
    // oratory +ical = oratorical (*oratoryical)
    (r"^(.*)ry \^ ica(l|lly|lity)$", "${1}rica${2}"),
    // == +ist ==
    // radical +ist = radicalist (*radicallist)
    (r"^(.*[l]) \^ is(t|ts)$", "${1}is${2}"),
    // == +ity ==
    // complementary +ity = complementarity (*complementaryity)
    (r"^(.*)ry \^ ity$", "${1}rity"),
    // disproportional +ity = disproportionality (*disproportionallity)
    (r"^(.*)l \^ ity$", "${1}lity"),
    // == +ive, +tive ==
    // perform +tive = performative (*performtive)
    (r"^(.+)rm \^ tiv(e|ity|ities)$", "${1}rmativ${2}"),
    // restore +tive = restorative
    (r"^(.+)e \^ tiv(e|ity|ities)$", "${1}ativ${2}"),
    // == +ize ==
    // token +ize = tokenize (*tokennize)
    // token +ise = tokenise (*tokennise)
    (r"^(.+)y \^ iz(e|es|ing|ed|er|ers|ation|ations|able|ability)$", "${1}iz${2}"),
    (r"^(.+)y \^ is(e|es|ing|ed|er|ers|ation|ations|able|ability)$", "${1}is${2}"),
    // conditional +ize = conditionalize (*conditionallize)
    (r"^(.+)al \^ iz(e|ed|es|ing|er|ers|ation|ations|m|ms|able|ability|abilities)$", "${1}aliz${2}"),
    (r"^(.+)al \^ is(e|ed|es|ing|er|ers|ation|ations|m|ms|able|ability|abilities)$", "${1}alis${2}"),
    // spectacular +ization = spectacularization (*spectacularrization)
    (r"^(.+)ar \^ iz(e|ed|es|ing|er|ers|ation|ations|m|ms)$", "${1}ariz${2}"),
    (r"^(.+)ar \^ is(e|ed|es|ing|er|ers|ation|ations|m|ms)$", "${1}aris${2}"),
    // category +ize/+ise = categorize/categorise (*categoryize/*categoryise)
    // custom +izable/+isable = customizable/customisable (*custommizable/*custommisable)
    // fantasy +ize = fantasize (*fantasyize)
    (r"^(.*[lmnty]) \^ iz(e|es|ing|ed|er|ers|ation|ations|m|ms|able|ability|abilities)$", "${1}iz${2}"),
    (r"^(.*[lmnty]) \^ is(e|es|ing|ed|er|ers|ation|ations|m|ms|able|ability|abilities)$", "${1}is${2}"),
    // == +olog ==
    // criminal + ology = criminology
    // criminal + ologist = criminalogist (*criminallologist)
    (r"^(.+)al \^ olog(y|ist|ists|ical|ically)$", "${1}olog${2}"),
    // == +ish ==
    // similar +ish = similarish (*similarrish)
    (r"^(.+)(ar|er|or) \^ ish$", "${1}${2}ish"),
    // free + ed = freed
    (r"^(.+e)e \^ (e.+)$", "${1}${2}"),
    // narrate + ing = narrating (silent e)
    (r"^(.+[bcdfghjklmnpqrstuvwxz])e \^ ([aeiouy].*)$", "${1}${2}"),
    // == misc ==
    // defer + ed = deferred (consonant doubling)   XXX monitor(stress not on last syllable)
    (r"^(.*(?:[bcdfghjklmnprstvwxyz]|qu)[aeiou])([bcdfgklmnprtvz]) \^ ([aeiouy].*)$", "${1}${2}${2}${3}"),
];

/// [`ENGLISH_RULES`], compiled to match in any case as in Plover.
static RULES: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    ENGLISH_RULES
        .iter()
        .map(|&(pattern, replacement)| {
            let regex = RegexBuilder::new(pattern)
                .case_insensitive(true)
                .build()
                .expect("the orthography rules should compile");
            (regex, replacement)
        })
        .collect()
});

/// Adds a suffix to a word with the first orthography rule that matches, or joins them as is.
///
/// Only the suffix up to its first space joins the word, and the rest follows, as in Plover.
pub fn add_suffix(word: &str, suffix: &str) -> String {
    let (suffix, rest) = match suffix.split_once(' ') {
        Some((suffix, rest)) => (suffix, Some(rest)),
        None => (suffix, None),
    };
    let joined = join(word, suffix);
    match rest {
        Some(rest) => format!("{joined} {rest}"),
        None => joined,
    }
}

/// Joins a word and a suffix without spaces by the first rule that matches.
fn join(word: &str, suffix: &str) -> String {
    let subject = format!("{word} ^ {suffix}");
    RULES
        .iter()
        .find_map(|(regex, replacement)| {
            let caps = regex.captures(&subject)?;
            let mut expanded = String::new();
            caps.expand(replacement, &mut expanded);
            Some(expanded)
        })
        .unwrap_or_else(|| format!("{word}{suffix}"))
}
