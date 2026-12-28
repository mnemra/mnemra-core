//! Connection-construction guard lint: R-0032 as amended (#4119, #4165).
//!
//! # Purpose
//!
//! A test must not reach a database by a path the fixture does not control.
//! This file (`cargo test --test lint_engine_construction`) FAILs on, in
//! executable code under `libs/mnemra-host/tests/` outside the fixture module
//! (`tests/common/shared_engine.rs`), and in every test-gated item elsewhere
//! under `libs/mnemra-host/`:
//!
//! - **engine symbols:** `EmbeddedEngine::start`, `start_embedded`,
//!   `postgresql_embedded` (retired with the engine, #4161 T24);
//! - **class (a):** `PgPoolOptions`, `PoolOptions`, `PgConnectOptions`,
//!   `ConnectOptions` anywhere; `PgPool`, `Pool`, `PgConnection`,
//!   `Connection` where the same path or method chain continues with
//!   `connect`, `connect_with`, `connect_lazy` or `connect_lazy_with`;
//! - **class (b):** the production pool-source function ([`POOL_SOURCES`]);
//! - **class (c):** `vars` / `vars_os`; `var`, `var_os`, `env!`,
//!   `option_env!` with a non-literal name or a name starting with one of
//!   [`GUARDED_PREFIXES`].
//!
//! It also holds every `Command::new` under `tests/` (the fixture module
//! included) to the count-pinned [`SPAWN_ALLOWLIST`].
//!
//! Exceptions are two lists. `tests/common/no_migrate_set.rs` (shared with the
//! R-0033 enumerator) excepts engine symbols and class (b) only. [`SENTINELS`]
//! excepts one never-connecting `connect_lazy` chain per entry. Neither
//! reaches a test-gated item outside `tests/`.
//!
//! `use` declarations are items, not executable code: classes (a) and (c) skip
//! them. The engine-symbol rules do not.
//!
//! # Design: default-deny token walk (Peter, 2026-10-14)
//!
//! Earlier revisions walked the `syn` AST and matched at enumerated
//! expression/item positions. Every position the walk did not list failed
//! open, and three review rounds found one more unlisted position each time
//! (macro invocations at item/impl/trait position, `use` and type positions,
//! `macro_rules!` bodies). This revision inverts the polarity:
//!
//! 1. **Detection is a whole-file token walk.** `scan_tokens` walks the
//!    file's `proc_macro2` token stream — every group, recursively — for the
//!    guarded symbols. Nothing is position-gated, so an item-position macro, a
//!    `macro_rules!` body, a `use` path, a type annotation, a
//!    qualified-self call (`<EmbeddedEngine>::start()`) and an opaque
//!    `Verbatim` region are all scanned by construction, not by listing.
//! 2. **Never matched:** attribute groups (`#[...]` / `#![...]` — which is
//!    also what `///` and `//!` doc comments lex to) and literals (string,
//!    char, byte, number tokens are never `Ident`s; a literal is only read as
//!    a call's argument). `//` comments never reach the token stream at all.
//!    `use` declarations are matched by the engine-symbol rules only.
//! 3. **The AST only attributes a hit to a context** (`attribute_item` and
//!    friends): each region of the file is rendered back to tokens and
//!    scanned under the name of its enclosing item. The key rule is in
//!    `no_migrate_set.rs` ("Function-name matching key").
//! 4. **Reconciliation closes the attribution step.** The attributed hit
//!    count per symbol must equal the whole-file count from step 1. Any hit
//!    the AST walk failed to place (an item/impl/trait variant added by a
//!    future `syn`, a region the partition misses) is emitted with context
//!    `UNATTRIBUTED_CONTEXT`, which no exception can match — it is a
//!    violation. A scan that attributes MORE than it detected panics: the
//!    partition and the detector disagree and neither can be trusted.
//!
//! Symbol matching (`scan_tokens`):
//!
//! - `start_embedded`, `postgresql_embedded`: any `Ident` token with that
//!   text, in any position (a call, a method name, a path segment, a `use`
//!   target, a definition).
//! - `EmbeddedEngine::start`: the ident `EmbeddedEngine` followed, at the same
//!   token-stream level, by the ident `start` with only `::`/angle-bracket
//!   generic-argument tokens in between (so `<EmbeddedEngine>::start` and
//!   `EmbeddedEngine::<T>::start` match; `use x::EmbeddedEngine; fn start`
//!   does not, because the `;` ends the lookahead).
//!
//! Any false positive this produces fails CLOSED (a loud violation to be
//! resolved or ruled on), the safe direction for a guard whose stated failure
//! mode is silent under-reporting.
//!
//! **What is scanned:** every token of every `.rs` file under `tests/`, and of
//! every test-gated item elsewhere in this crate, other than attributes and
//! literals — including macro invocations and `macro_rules!` bodies defined
//! there. The fixture module `common/shared_engine.rs` is exempt from the
//! construction rules, not from the spawn allowlist.
//!
//! **What remains out of scope (each passes a syntactic walk):**
//! - Macros defined OUTSIDE `tests/` (in `libs/mnemra-host/src/` or a
//!   dependency) whose expansion constructs an engine: the call site shows
//!   only the macro's arguments. Closing that needs real macro expansion.
//! - Aliasing: `use ...::EmbeddedEngine as Eng; Eng::start()`, `type Eng2 =
//!   EmbeddedEngine; Eng2::start()`, and re-export under another name from
//!   library code. The alias declaration of a matched symbol is itself a hit
//!   only where it names `postgresql_embedded` or `start_embedded`.
//! - `Self::start()` inside `impl ... for EmbeddedEngine`.
//! - Argument assembly across tokens: `call_assoc!(EmbeddedEngine, start)`
//!   (a narrowing against an earlier matcher that ignored punctuation
//!   between the two idents), and token pasting (`paste!`, `concat_idents!`).
//! - Tests that call `mnemra_host::run_with`, `ConnectionTarget::connect` or
//!   another library entry point that connects from production code.
//! - A renaming import (`use std::env::var as v;`, `use .. PgPool as P;`,
//!   `use std::process::Command as C;`): the declaration is not matched.
//! - A chain split over bindings (`let o = PgPool::options(); o.connect(u)`),
//!   and a trait method on a value (`options.connect()`).
//! - Driver types class (a) does not list, `PgListener` and `AnyPool` among
//!   them.
//! - A spawned `Command` configured by a helper in another file, or built with
//!   `Command::from`.
//! - `include!` of a file the walk does not reach.
//! - Fix tracked on #5168: `ConnectionTarget::connect` (above);
//!   `#[sqlx::test]`, which connects by itself from `DATABASE_URL` or `.env`
//!   (attributes are not matched: the R-0032 text excludes them);
//!   `pool.options().clone().connect_with(..)`; `Postgres::create_database`
//!   and its siblings; and a bare `var` passed as a value (`names.map(var)`).
//! - Attribute arguments (skipped by design: `#[cfg_attr(.., foo(..))]`,
//!   proc-macro attributes), and `#[path = "..."]` modules pointing outside
//!   `tests/` (their files are not walked unless also under `tests/`).
//! - Production (not test-gated) code, and every other crate (`cmd/`).
//!
//! Raw identifiers are normalised (`r#start_embedded`, `EmbeddedEngine::r#start`
//! still match).
//!
//! This lint catches accidental drift by a cooperating author, not
//! adversarial evasion; the list above is the evasion boundary.
//!
//! # Obligations on what must never match
//!
//! - **(i) ordinary comments** — `//` and `/* */` are discarded by the lexer.
//! - **(ii) doc comments** — `///`/`//!` lex to `#[doc = "..."]` attribute
//!   groups, skipped by `scan_tokens`.
//! - **(iii) literal contents** — a `Literal` token is never an `Ident`; this
//!   is also what keeps the lint from self-flagging on its own fixture
//!   consts, see `lint_does_not_self_flag_on_its_own_fixture_literals`.
//!
//! # Spec requirements traced
//!
//! R-0032 as amended and V0 R-0120-f (the rules and exceptions); V0
//! R-0120-a(1) (spawns); R-0033 (references `no_migrate_set.rs`, not
//! re-declared here).

#[path = "common/no_migrate_set.rs"]
mod no_migrate_set;

use mnemra_host::storage::postgres::connection_url::{Mode, ParsedUrl, parse};
use no_migrate_set::{NO_MIGRATE_SET, NoMigrateEntry};
use proc_macro2::{Delimiter, Group, TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use syn::ext::IdentExt;
use syn::{ImplItem, Item, Stmt, TraitItem};

// ---------------------------------------------------------------------------
// Lint engine: whole-file token walk + AST attribution
// ---------------------------------------------------------------------------

/// Context given to a hit the AST attribution step could not place. No
/// exception entry may match it (see `is_excepted`): an unattributable hit is
/// a violation by construction.
const UNATTRIBUTED_CONTEXT: &str = "<unattributed>";

/// One occurrence of a guarded symbol in a token stream.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Hit {
    symbol: String,
    /// What the rules that admit or refuse a site need to know about it: the
    /// literal a `connect_lazy` chain is handed, the program a `Command::new`
    /// spawns, or the variable name an `.env(` call passes.
    arg: Option<String>,
    /// For `Command::new`: its builder chain calls `env_clear`.
    cleared: bool,
}

impl Hit {
    fn new(symbol: impl Into<String>) -> Self {
        Self {
            symbol: symbol.into(),
            arg: None,
            cleared: false,
        }
    }
}

/// A lint finding: a [`Hit`] with the context key of its enclosing item (rule:
/// `no_migrate_set.rs`, "Function-name matching key").
#[derive(Debug, Clone, PartialEq, Eq)]
struct LintViolation {
    symbol: String,
    context: String,
    arg: Option<String>,
    cleared: bool,
}

impl LintViolation {
    fn new(symbol: &str, context: &str) -> Self {
        Self::from_hit(Hit::new(symbol), context)
    }

    fn from_hit(hit: Hit, context: &str) -> Self {
        Self {
            symbol: hit.symbol,
            context: context.to_string(),
            arg: hit.arg,
            cleared: hit.cleared,
        }
    }
}

const SYM_ENGINE_START: &str = "EmbeddedEngine::start";
const SYM_START_EMBEDDED: &str = "start_embedded";
const SYM_PG_EMBEDDED: &str = "postgresql_embedded";

const SYM_SPAWN: &str = "Command::new";
const SYM_ENV: &str = ".env";
const SYM_ENVS: &str = ".envs";

/// Class (b): the host's production pool-source functions, as `(type, fn)`.
/// `every_pool_source_resolves_to_a_function_definition` fails on a name that
/// no longer exists.
const POOL_SOURCES: &[(&str, &str)] = &[("EmbeddedEngine", "start")];

/// Class (a): every use of these constructs or configures a connection.
const ALWAYS_CONSTRUCTS: [&str; 4] = [
    "PgPoolOptions",
    "PoolOptions",
    "PgConnectOptions",
    "ConnectOptions",
];
/// Class (a): these construct only where the path continues with a connect call.
const CONSTRUCTS_ON_CONNECT: [&str; 4] = ["PgPool", "Pool", "PgConnection", "Connection"];
const CONNECT_CALLS: [&str; 4] = [
    "connect",
    "connect_with",
    "connect_lazy",
    "connect_lazy_with",
];

/// Class (c): a variable under one of these carries a database credential or a
/// test-run identity.
const GUARDED_PREFIXES: [&str; 2] = ["MNEMRA_DATABASE_", "MNEMRA_TEST_"];

/// True for the symbols `NO_MIGRATE_SET` may except.
fn is_engine_symbol(symbol: &str) -> bool {
    [SYM_ENGINE_START, SYM_START_EMBEDDED, SYM_PG_EMBEDDED].contains(&symbol)
}

/// True for the hits the spawn allowlist judges, not the construction rules.
fn is_spawn_symbol(symbol: &str) -> bool {
    [SYM_SPAWN, SYM_ENV, SYM_ENVS].contains(&symbol)
}

/// The attribution step: partition the parsed file's items into hits keyed
/// by context. Injectable so a test can run a no-op attributor and prove
/// `reconcile` is wired in (the only thing standing between a broken
/// partition and a silent pass).
type Attributor = fn(&syn::File, &mut Vec<LintViolation>);

fn attribute_file(ast: &syn::File, out: &mut Vec<LintViolation>) {
    for item in &ast.items {
        attribute_item(item, out);
    }
}

/// Run the lint over a string of Rust source code.
///
/// Returns every occurrence of the guarded symbols anywhere in the
/// source's tokens except inside attributes and literals, each with its
/// context key. `Err` means the source did not parse or lex — the caller
/// names the file and fails closed. This function has no notion of "the
/// fixture module" or "the exception list" — those are scan-level (per-file)
/// concerns applied by the production scan test below.
fn try_lint(source: &str) -> Result<Vec<LintViolation>, String> {
    run_lint_with(source, attribute_file)
}

fn run_lint_with(source: &str, attributor: Attributor) -> Result<Vec<LintViolation>, String> {
    let ast = syn::parse_file(source).map_err(|e| format!("does not parse: {e}"))?;
    let whole: TokenStream = source.parse().map_err(|e| format!("does not lex: {e}"))?;

    // Authority: what is in the file at all.
    let mut detected = Vec::new();
    scan_tokens(whole, false, &mut |hit| detected.push(hit.symbol));

    // Attribution: the same tokens, partitioned by enclosing item.
    let mut violations = Vec::new();
    attributor(&ast, &mut violations);

    let detected: Vec<&str> = detected.iter().map(String::as_str).collect();
    reconcile(&detected, &mut violations);
    Ok(violations)
}

/// Fixture-test convenience: panics on an unparseable fixture.
fn run_lint(source: &str) -> Vec<LintViolation> {
    try_lint(source).unwrap_or_else(|e| panic!("lint fixture {e}"))
}

/// Reconciliation: per symbol, the attributed hit count must equal the
/// whole-file detected count. A shortfall is emitted as `UNATTRIBUTED_CONTEXT`
/// violations (fail closed); a surplus means the partition and the detector
/// disagree, and panics.
fn reconcile(detected: &[&str], violations: &mut Vec<LintViolation>) {
    // The engine symbols first, in a fixed order; then the rest as first seen.
    let mut symbols: Vec<String> = Vec::new();
    for sym in [SYM_ENGINE_START, SYM_START_EMBEDDED, SYM_PG_EMBEDDED]
        .into_iter()
        .chain(detected.iter().copied())
        .chain(violations.iter().map(|v| v.symbol.as_str()))
    {
        if !symbols.iter().any(|s| s == sym) {
            symbols.push(sym.to_string());
        }
    }
    for sym in symbols {
        let want = detected.iter().filter(|s| **s == sym).count();
        let got = violations.iter().filter(|v| v.symbol == sym).count();
        assert!(
            got <= want,
            "guard lint attribution found {got} `{sym}` hit(s) but the whole-file \
            token walk found only {want} — the partition and the detector disagree"
        );
        for _ in got..want {
            violations.push(LintViolation::new(&sym, UNATTRIBUTED_CONTEXT));
        }
    }
}

fn is_punct(tt: Option<&TokenTree>, c: char) -> bool {
    matches!(tt, Some(TokenTree::Punct(p)) if p.as_char() == c)
}

fn ident_text(tt: Option<&TokenTree>) -> Option<String> {
    match tt {
        Some(TokenTree::Ident(id)) => Some(id.unraw().to_string()),
        _ => None,
    }
}

fn paren_group(tt: Option<&TokenTree>) -> Option<&Group> {
    match tt {
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Parenthesis => Some(g),
        _ => None,
    }
}

fn string_literal(tt: &TokenTree) -> Option<String> {
    let TokenTree::Literal(literal) = tt else {
        return None;
    };
    match syn::parse_str::<syn::LitStr>(&literal.to_string()) {
        Ok(s) => Some(s.value()),
        Err(_) => None, // a number or char literal is not a string
    }
}

/// The group's first argument, when it is a string literal and nothing else.
fn first_string_argument(group: &Group) -> Option<String> {
    let tokens: Vec<TokenTree> = group.stream().into_iter().collect();
    if tokens.len() > 1 && !is_punct(tokens.get(1), ',') {
        return None;
    }
    tokens.first().and_then(string_literal)
}

/// The group's only argument, when it is a string literal (a trailing comma is
/// allowed).
fn sole_string_argument(group: &Group) -> Option<String> {
    if group.stream().into_iter().count() > 2 {
        return None;
    }
    first_string_argument(group)
}

/// Walk a token stream for the guarded symbols, calling `hit` for each. Skips
/// attribute groups and never inspects a literal except as a call's argument.
/// `in_use` is set inside a `use` declaration, where only the engine symbols
/// are matched.
fn scan_tokens(ts: TokenStream, in_use: bool, hit: &mut dyn FnMut(Hit)) {
    let tokens: Vec<TokenTree> = ts.into_iter().collect();
    let mut in_use_here = in_use;
    let mut i = 0;
    while i < tokens.len() {
        match &tokens[i] {
            // Attribute: `#` `[...]` or `#` `!` `[...]`. Everything else
            // starting with `#` (e.g. quote-style interpolation) falls through
            // as an ordinary punct.
            TokenTree::Punct(p) if p.as_char() == '#' => {
                let mut j = i + 1;
                if is_punct(tokens.get(j), '!') {
                    j += 1;
                }
                if matches!(
                    tokens.get(j),
                    Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket
                ) {
                    i = j + 1;
                    continue;
                }
            }
            TokenTree::Punct(p) if p.as_char() == ';' => in_use_here = in_use,
            TokenTree::Group(g) => scan_tokens(g.stream(), in_use_here, hit),
            TokenTree::Ident(id) => {
                // `use<..>` is a precise-capture bound, not a declaration.
                if id == "use" && !is_punct(tokens.get(i + 1), '<') {
                    in_use_here = true;
                }
                let name = id.unraw().to_string();
                scan_engine_ident(&name, &tokens[i + 1..], hit);
                if !in_use_here {
                    scan_constructor_ident(&name, &tokens[i + 1..], hit);
                    scan_environment_ident(&name, &tokens, i, hit);
                    scan_spawn_ident(&name, &tokens, i, hit);
                }
            }
            // Obligation (iii): literal contents are never matched.
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
        i += 1;
    }
}

/// The engine symbols and class (b).
fn scan_engine_ident(name: &str, rest: &[TokenTree], hit: &mut dyn FnMut(Hit)) {
    if name == SYM_START_EMBEDDED {
        hit(Hit::new(SYM_START_EMBEDDED));
    } else if name == SYM_PG_EMBEDDED {
        hit(Hit::new(SYM_PG_EMBEDDED));
    }
    for (type_name, function) in POOL_SOURCES {
        if name == *type_name && path_reaches(rest, function).is_some() {
            hit(Hit::new(format!("{type_name}::{function}")));
        }
    }
}

/// Class (a).
fn scan_constructor_ident(name: &str, rest: &[TokenTree], hit: &mut dyn FnMut(Hit)) {
    let connects = connect_on_chain(rest);
    let symbol = if ALWAYS_CONSTRUCTS.contains(&name) {
        format!("(a) {name}")
    } else if let Some((call, _)) = &connects
        && CONSTRUCTS_ON_CONNECT.contains(&name)
    {
        format!("(a) {name}::{call}")
    } else {
        return;
    };
    hit(Hit {
        symbol,
        arg: connects.and_then(|(_, lazy_literal)| lazy_literal),
        cleared: false,
    });
}

/// Class (c).
fn scan_environment_ident(name: &str, tokens: &[TokenTree], i: usize, hit: &mut dyn FnMut(Hit)) {
    let before = |n: usize| i.checked_sub(n).and_then(|j| tokens.get(j));
    let next = tokens.get(i + 1);
    let through_env_module = is_punct(before(1), ':')
        && is_punct(before(2), ':')
        && ident_text(before(3)).as_deref() == Some("env");
    // `x.var()` is a method and `fn var()` a definition; `0..var()` is a call.
    let declares_or_method = (is_punct(before(1), '.') && !is_punct(before(2), '.'))
        || ident_text(before(1)).as_deref() == Some("fn");

    let refused = match name {
        "vars" | "vars_os" => (through_env_module
            || (paren_group(next).is_some() && !declares_or_method))
            .then(|| format!("(c) {name}")),
        "var" | "var_os" => match paren_group(next) {
            Some(group) if !declares_or_method => guarded_name(name, sole_string_argument(group)),
            // Not called: passed as a value, or given generic arguments.
            None if through_env_module => guarded_name(name, None),
            _ => None,
        },
        "env" | "option_env" if is_punct(next, '!') => match tokens.get(i + 2) {
            Some(TokenTree::Group(group)) => {
                guarded_name(&format!("{name}!"), first_string_argument(group))
            }
            _ => None,
        },
        _ => None,
    };
    if let Some(symbol) = refused {
        hit(Hit::new(symbol));
    }
}

/// The class (c) symbol for a read of `variable` through `form`, or `None` for
/// a literal name outside the guarded prefixes. A name that is not a literal is
/// refused: a `const` or `concat!` would evade the prefix match.
fn guarded_name(form: &str, variable: Option<String>) -> Option<String> {
    match variable {
        None => Some(format!("(c) {form} non-literal")),
        Some(v) if GUARDED_PREFIXES.iter().any(|p| v.starts_with(p)) => {
            Some(format!("(c) {form} {v}"))
        }
        Some(_) => None,
    }
}

/// `Command::new`, and the `.env(` / `.envs(` calls a spawn entry pins.
fn scan_spawn_ident(name: &str, tokens: &[TokenTree], i: usize, hit: &mut dyn FnMut(Hit)) {
    let rest = &tokens[i + 1..];
    if name == "Command"
        && let Some(new_at) = path_reaches(rest, "new")
    {
        let call = paren_group(rest.get(new_at + 1));
        hit(Hit {
            symbol: SYM_SPAWN.to_string(),
            arg: call.map(|g| g.stream().into_iter().map(|t| t.to_string()).collect()),
            cleared: call.is_some() && chain_calls(&rest[new_at + 2..], "env_clear"),
        });
        return;
    }
    let before = |n: usize| i.checked_sub(n).and_then(|j| tokens.get(j));
    let method = is_punct(before(1), '.');
    let associated = is_punct(before(1), ':')
        && is_punct(before(2), ':')
        && ident_text(before(3)).as_deref() == Some("Command");
    let symbol = match name {
        "env" => SYM_ENV,
        "envs" => SYM_ENVS,
        _ => return,
    };
    if let Some(group) = paren_group(rest.first())
        && (method || associated)
    {
        hit(Hit {
            symbol: symbol.to_string(),
            arg: first_string_argument(group),
            cleared: false,
        });
    }
}

/// Where the path starting before `rest` reaches the ident `target`, going only
/// through `:` puncts and `<...>` generic arguments.
fn path_reaches(rest: &[TokenTree], target: &str) -> Option<usize> {
    let mut depth = 0usize;
    let mut colon = false;
    for (at, tt) in rest.iter().enumerate() {
        match tt {
            TokenTree::Punct(p) => match p.as_char() {
                '<' => depth += 1,
                '>' => depth = depth.saturating_sub(1),
                ':' => colon = colon || depth == 0,
                _ if depth > 0 => {}
                _ => return None,
            },
            TokenTree::Ident(_) if depth > 0 => {}
            TokenTree::Ident(id) => return (colon && id.unraw() == target).then_some(at),
            TokenTree::Group(_) | TokenTree::Literal(_) if depth > 0 => {}
            TokenTree::Group(_) | TokenTree::Literal(_) => return None,
        }
    }
    None
}

/// Follow the path and method chain after a type name to its first connect
/// call. Returns the call's name and, for `connect_lazy`, its literal argument.
fn connect_on_chain(rest: &[TokenTree]) -> Option<(&'static str, Option<String>)> {
    let mut depth = 0usize;
    // Set after `::`, `.` or `as`: the next ident names a segment or method.
    let mut segment = false;
    for (at, tt) in rest.iter().enumerate() {
        match tt {
            TokenTree::Punct(p) => match p.as_char() {
                '<' => depth += 1,
                // The `>` of `->` closes nothing.
                '>' if at > 0 && is_punct(rest.get(at - 1), '-') => {}
                // At depth 0 this closes a qualified self: `<PgPool>::`.
                '>' => depth = depth.saturating_sub(1),
                _ if depth > 0 => {}
                ':' | '.' => segment = true,
                '?' => {}
                _ => return None,
            },
            _ if depth > 0 => {}
            TokenTree::Ident(id) if id == "as" => segment = true,
            TokenTree::Ident(id) if segment => {
                let name = id.unraw().to_string();
                if let Some(call) = CONNECT_CALLS.iter().find(|c| **c == name) {
                    let lazy_literal = (*call == "connect_lazy")
                        .then(|| paren_group(rest.get(at + 1)).and_then(sole_string_argument))
                        .flatten();
                    return Some((*call, lazy_literal));
                }
                segment = false;
            }
            TokenTree::Group(g) if g.delimiter() == Delimiter::Parenthesis => {}
            TokenTree::Ident(_) | TokenTree::Group(_) | TokenTree::Literal(_) => return None,
        }
    }
    None
}

/// True if the method chain starting at `rest` calls `method`.
fn chain_calls(rest: &[TokenTree], method: &str) -> bool {
    let mut at = 0;
    while at < rest.len() {
        if is_punct(rest.get(at), '?') {
            at += 1;
            continue;
        }
        if !is_punct(rest.get(at), '.') {
            return false;
        }
        let Some(name) = ident_text(rest.get(at + 1)) else {
            return false;
        };
        at += 2;
        if paren_group(rest.get(at)).is_some() {
            if name == method {
                return true;
            }
            at += 1;
        }
    }
    false
}

fn scan_into(ts: TokenStream, ctx: &str, out: &mut Vec<LintViolation>) {
    scan_tokens(ts, false, &mut |hit| {
        out.push(LintViolation::from_hit(hit, ctx))
    });
}

/// Context key for an item-position / impl-position / trait-position macro
/// invocation or `macro_rules!` definition: the macro's own ident if it has
/// one (`macro_rules! name`), else the last segment of its path
/// (`thread_local`).
fn macro_key(ident: Option<&syn::Ident>, mac: &syn::Macro) -> String {
    match ident {
        Some(i) => i.to_string(),
        None => mac
            .path
            .segments
            .last()
            .map_or_else(|| UNATTRIBUTED_CONTEXT.to_string(), |s| s.ident.to_string()),
    }
}

/// Context key for an item with no fn/macro rule: its own ident where it has
/// one, else a fixed `<kind>` tag no exception entry can name.
fn item_key(item: &Item) -> String {
    match item {
        Item::Const(i) => i.ident.to_string(),
        Item::Static(i) => i.ident.to_string(),
        Item::Struct(i) => i.ident.to_string(),
        Item::Enum(i) => i.ident.to_string(),
        Item::Union(i) => i.ident.to_string(),
        Item::Type(i) => i.ident.to_string(),
        Item::TraitAlias(i) => i.ident.to_string(),
        Item::ExternCrate(i) => i.ident.to_string(),
        Item::Macro(i) => macro_key(i.ident.as_ref(), &i.mac),
        Item::Use(_) => "<use>".to_string(),
        Item::ForeignMod(_) => "<extern>".to_string(),
        Item::Verbatim(_) => "<verbatim>".to_string(),
        // An item kind added by a future `syn`: no key rule. The hit still
        // exists in the whole-file walk, so reconciliation reports it.
        _ => UNATTRIBUTED_CONTEXT.to_string(),
    }
}

/// Attribute every token of `item` to a context. Fn-like items scan their own
/// header under their ident and recurse into nested items; container items
/// (`mod`, `impl`, `trait`) scan their header and recurse. Everything else is
/// scanned whole under `item_key`.
fn attribute_item(item: &Item, out: &mut Vec<LintViolation>) {
    match item {
        Item::Fn(f) => {
            let ctx = f.sig.ident.to_string();
            let mut header = f.clone();
            header.block.stmts.clear();
            scan_into(header.to_token_stream(), &ctx, out);
            attribute_block(&f.block, &ctx, out);
        }
        Item::Mod(m) => {
            let ctx = m.ident.to_string();
            let mut header = m.clone();
            header.content = None;
            scan_into(header.to_token_stream(), &ctx, out);
            if let Some((_, items)) = &m.content {
                items.iter().for_each(|i| attribute_item(i, out));
            }
        }
        Item::Impl(imp) => {
            let mut header = imp.clone();
            header.items.clear();
            scan_into(header.to_token_stream(), "<impl>", out);
            imp.items.iter().for_each(|i| attribute_impl_item(i, out));
        }
        Item::Trait(t) => {
            let ctx = t.ident.to_string();
            let mut header = t.clone();
            header.items.clear();
            scan_into(header.to_token_stream(), &ctx, out);
            t.items.iter().for_each(|i| attribute_trait_item(i, out));
        }
        other => scan_into(other.to_token_stream(), &item_key(other), out),
    }
}

fn attribute_impl_item(item: &ImplItem, out: &mut Vec<LintViolation>) {
    match item {
        ImplItem::Fn(m) => {
            let ctx = m.sig.ident.to_string();
            let mut header = m.clone();
            header.block.stmts.clear();
            scan_into(header.to_token_stream(), &ctx, out);
            attribute_block(&m.block, &ctx, out);
        }
        ImplItem::Const(c) => scan_into(c.to_token_stream(), &c.ident.to_string(), out),
        ImplItem::Type(t) => scan_into(t.to_token_stream(), &t.ident.to_string(), out),
        ImplItem::Macro(m) => scan_into(m.to_token_stream(), &macro_key(None, &m.mac), out),
        ImplItem::Verbatim(ts) => scan_into(ts.clone(), "<verbatim>", out),
        // A variant added by a future `syn`: left unscanned here, reported by
        // run_lint's reconciliation as UNATTRIBUTED_CONTEXT.
        _ => {}
    }
}

fn attribute_trait_item(item: &TraitItem, out: &mut Vec<LintViolation>) {
    match item {
        TraitItem::Fn(m) => {
            let ctx = m.sig.ident.to_string();
            let mut header = m.clone();
            if let Some(block) = &mut header.default {
                block.stmts.clear();
            }
            scan_into(header.to_token_stream(), &ctx, out);
            if let Some(block) = &m.default {
                attribute_block(block, &ctx, out);
            }
        }
        TraitItem::Const(c) => scan_into(c.to_token_stream(), &c.ident.to_string(), out),
        TraitItem::Type(t) => scan_into(t.to_token_stream(), &t.ident.to_string(), out),
        TraitItem::Macro(m) => scan_into(m.to_token_stream(), &macro_key(None, &m.mac), out),
        TraitItem::Verbatim(ts) => scan_into(ts.clone(), "<verbatim>", out),
        // Same fail-closed route as attribute_impl_item.
        _ => {}
    }
}

/// A block's statements: a nested item gets its own context (a fn nested in a
/// fn body is keyed by its own ident); every other statement belongs to the
/// enclosing fn's context — including items nested inside an expression
/// (closure or block-expression bodies), which are not separately keyed.
fn attribute_block(block: &syn::Block, ctx: &str, out: &mut Vec<LintViolation>) {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Item(item) => attribute_item(item, out),
            other => scan_into(other.to_token_stream(), ctx, out),
        }
    }
}

/// True if any entry in `entries` excepts this hit in the given `binary` (file
/// stem under `tests/`). Only engine symbols (class (b) among them) can be
/// excepted: never a constructor, an environment read or a spawn. A
/// whole-binary entry matches any context in that binary; a function-granular
/// entry matches only the named one — see `NoMigrateEntry::excepts`. An
/// unattributable hit is never excepted, by either variant (fail closed).
/// Parameterized over `entries` so the production scan and the regression
/// tests share one implementation.
fn is_excepted(entries: &[NoMigrateEntry], binary: &str, v: &LintViolation) -> bool {
    is_engine_symbol(&v.symbol)
        && v.context != UNATTRIBUTED_CONTEXT
        && entries.iter().any(|e| e.excepts(binary, &v.context))
}

/// True for a hit the fixture module is allowed. It is the one legitimate
/// construction site, and its spawns are held to the allowlist like any file's.
fn fixture_exempts(file: &str, v: &LintViolation) -> bool {
    file == FIXTURE_MODULE_RELATIVE_PATH && !is_spawn_symbol(&v.symbol)
}

// ---------------------------------------------------------------------------
// Sentinel list (V0 R-0120-f(ii))
// ---------------------------------------------------------------------------

/// A `connect_lazy` chain whose pool must never reach a server.
#[derive(Debug)]
struct Sentinel {
    /// Path relative to `tests/`.
    file: &'static str,
    function: &'static str,
    literal: &'static str,
}

const SENTINEL_COUNT: usize = 3;

const SENTINELS: &[Sentinel] = &[
    Sentinel {
        file: "health_listener.rs",
        function: "unreachable_lazy_pool",
        literal: "postgres://health_red_test:health_red_test@127.0.0.1:1/health_red_test",
    },
    Sentinel {
        file: "coordination_failclosed.rs",
        function: "coordination_bound_dominates_the_pool_acquire_timeout",
        literal: "postgres://coord_red_ac3:coord_red_ac3@127.0.0.1:1/coord_red_ac3",
    },
    Sentinel {
        file: "host_fn_allowlist_enforcement.rs",
        function: "server_advertises_only_the_verified_manifests_verbs",
        literal: "postgres://unused@127.0.0.1:1/unused",
    },
];

/// The one evaluator of "this URL can only target loopback port 1".
fn sentinel_admits(literal: &str) -> bool {
    matches!(parse(literal, Mode::Sentinel), Ok(ParsedUrl::Sentinel))
}

/// True if an entry admits this site, and counts it. An entry admits one site:
/// the class (a) token heading a `connect_lazy` chain whose literal equals the
/// entry's. A token nested in one of the chain's arguments heads its own chain,
/// so it is judged on its own.
fn admit_by_sentinel(
    entries: &[Sentinel],
    sites: &mut [usize],
    file: &str,
    v: &LintViolation,
) -> bool {
    let Some(literal) = v.arg.as_deref() else {
        return false;
    };
    if !v.symbol.starts_with("(a) ") || !sentinel_admits(literal) {
        return false;
    }
    let found = entries
        .iter()
        .position(|e| e.file == file && e.function == v.context && e.literal == literal);
    match found {
        Some(i) if sites[i] == 0 => {
            sites[i] = 1;
            true
        }
        _ => false,
    }
}

/// What is wrong with the sentinel list itself, after the scan.
fn sentinel_problems(entries: &[Sentinel], pin: usize, sites: &[usize]) -> Vec<String> {
    let mut problems = Vec::new();
    if entries.len() != pin {
        let files: Vec<&str> = entries.iter().map(|e| e.file).collect();
        problems.push(format!(
            "the sentinel list has {} entries, pinned at {pin}: {files:?}",
            entries.len()
        ));
    }
    for (e, admitted) in entries.iter().zip(sites) {
        if !sentinel_admits(e.literal) {
            problems.push(format!(
                "[{}] sentinel entry for {} records a literal the parser refuses in sentinel mode",
                e.file, e.function
            ));
        }
        if *admitted != 1 {
            problems.push(format!(
                "[{}] sentinel entry for {} admits no site: stale, remove or correct it",
                e.file, e.function
            ));
        }
    }
    problems
}

// ---------------------------------------------------------------------------
// Spawn allowlist (V0 R-0120-a(1), #4165)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
enum Spawns {
    /// A program other than the production host binary.
    Other,
    /// The production binary. `variables` are the names its `.env(` calls pass.
    Production {
        variables: &'static [&'static str],
        inherits_environment: bool,
    },
}

/// One `Command::new` site.
///
/// An `Other` entry's program must show by itself that it is not the host: a
/// string literal without `mnemra` in it, or [`RUNNING_TEST_BINARY`]. The
/// `"bash"` and `"cargo"` entries pin the program and not its arguments, and
/// every `Other` child inherits the whole environment.
#[derive(Debug, Clone, Copy)]
struct SpawnEntry {
    /// Path relative to `tests/`.
    file: &'static str,
    function: &'static str,
    /// The argument of `Command::new`, tokens joined without spaces.
    program: &'static str,
    spawns: Spawns,
}

/// The one `Other` program that is not a literal: the test binary itself.
const RUNNING_TEST_BINARY: &str = r#"std::env::current_exe().expect("current_exe")"#;

fn is_not_the_host(program: &str) -> bool {
    program == RUNNING_TEST_BINARY
        || syn::parse_str::<syn::LitStr>(program).is_ok_and(|s| !s.value().contains("mnemra"))
}

const SPAWN_SITE_COUNT: usize = 10;

/// INTERIM, removed by #4161 T17: the three smoke spawns do not yet call
/// `env_clear()`, so the host under test inherits the whole test environment.
/// Today that includes `GITHUB_TOKEN`, in CI and under `just ci` (locally,
/// whatever the developer exported). `MNEMRA_TEST_DATABASE_URL` (the harness
/// credential, `CREATEDB CREATEROLE`) and `MNEMRA_TEST_RUN_ID` join from T9,
/// the first in-chain run with them in the test process. All of it ends at T17,
/// which adds `env_clear()` to all three and sets this to 0; #4161 T22's
/// `proc_environ_asserted` marker check is the tripwire that the replacing
/// assertion runs.
const INTERIM_INHERITING_SPAWNS: usize = 3;

const SMOKE_HOST: Spawns = Spawns::Production {
    variables: &["MNEMRA_TOKEN_FILE", "MNEMRA_HEALTH_PORT"],
    inherits_environment: true,
};

const fn other(file: &'static str, function: &'static str, program: &'static str) -> SpawnEntry {
    SpawnEntry {
        file,
        function,
        program,
        spawns: Spawns::Other,
    }
}

const fn smoke_host(function: &'static str) -> SpawnEntry {
    SpawnEntry {
        file: "smoke_e2e.rs",
        function,
        program: "&binary_path",
        spawns: SMOKE_HOST,
    }
}

const SPAWN_ALLOWLIST: &[SpawnEntry] = &[
    other("ci_reap_baseline.rs", "spawn_marker_process", "\"bash\""),
    other("ci_reap_baseline.rs", "run_ci_reap_function", "\"bash\""),
    other("ci_reap_baseline.rs", "run_isolated", "\"bash\""),
    other("mcp_feature_guard.rs", "cargo", "\"cargo\""),
    other(
        "postgres_engine.rs",
        "fixture_watchdog_exits_101_when_no_call_for_limit",
        RUNNING_TEST_BINARY,
    ),
    other(
        "postgres_engine_cold_start.rs",
        "copy_theseus_tree",
        "\"cp\"",
    ),
    smoke_host("production_binary_serves_mcp_over_stdio_with_health_only_listener"),
    smoke_host("production_binary_ends_the_session_on_an_over_cap_incoming_line"),
    smoke_host("production_binary_refuses_a_request_before_initialize"),
    other("smoke_e2e.rs", "listening_tcp_ports", "\"lsof\""),
];

/// Judge the spawn hits of the whole tree against an allowlist. `hits` pairs
/// each hit with its file, relative to `tests/`.
fn spawn_problems(
    hits: &[(String, LintViolation)],
    entries: &[SpawnEntry],
    site_pin: usize,
    interim_pin: usize,
) -> Vec<String> {
    let mut problems = Vec::new();
    let mut used = vec![false; entries.len()];
    for (file, v) in hits.iter().filter(|(_, v)| v.symbol == SYM_SPAWN) {
        let found = entries.iter().enumerate().find(|(i, e)| {
            e.file == file
                && e.function == v.context
                && Some(e.program) == v.arg.as_deref()
                && !used[*i]
        });
        let Some((i, entry)) = found else {
            problems.push(format!(
                "[{file}] unlisted Command::new({}) in {}: add a spawn entry, \
                 `Production` if it spawns the host",
                v.arg.as_deref().unwrap_or("<not called>"),
                v.context
            ));
            continue;
        };
        used[i] = true;
        if let Spawns::Production {
            inherits_environment,
            ..
        } = entry.spawns
        {
            if !inherits_environment && !v.cleared {
                problems.push(format!(
                    "[{file}] production spawn in {} without env_clear()",
                    v.context
                ));
            }
            if inherits_environment && v.cleared {
                problems.push(format!(
                    "[{file}] production spawn in {} calls env_clear(): remove its interim exception",
                    v.context
                ));
            }
        }
    }

    let mut interim = 0;
    for (e, found) in entries.iter().zip(&used) {
        if !found {
            problems.push(format!(
                "[{}] spawn entry for {} has no site: stale",
                e.file, e.function
            ));
        }
        if matches!(e.spawns, Spawns::Other) && !is_not_the_host(e.program) {
            problems.push(format!(
                "[{}] spawn entry for {} is `Other`, but {} does not show it is not the \
                 host: list a host spawn as `Production`",
                e.file, e.function, e.program
            ));
        }
        if let Spawns::Production {
            variables,
            inherits_environment,
        } = e.spawns
        {
            if inherits_environment {
                interim += 1;
                if e.file != "smoke_e2e.rs" {
                    problems.push(format!(
                        "[{}] only smoke_e2e.rs holds the interim environment exception",
                        e.file
                    ));
                }
            }
            for name in variables {
                if name.starts_with("MNEMRA_TEST_") {
                    problems.push(format!(
                        "[{}] spawn entry for {} lists {name}: no test credential or run \
                         identity is passed to the host",
                        e.file, e.function
                    ));
                }
                let passed = hits.iter().any(|(file, v)| {
                    file == e.file
                        && v.context == e.function
                        && v.symbol == SYM_ENV
                        && v.arg.as_deref() == Some(*name)
                });
                if !passed {
                    problems.push(format!(
                        "[{}] spawn entry for {} lists {name}, which no .env( call passes: stale",
                        e.file, e.function
                    ));
                }
            }
        }
    }
    if interim != interim_pin {
        problems.push(format!(
            "{interim} spawn(s) inherit the environment by interim exception, pinned at {interim_pin}"
        ));
    }
    if entries.len() != site_pin {
        problems.push(format!(
            "the spawn allowlist lists {} site(s), pinned at {site_pin}",
            entries.len()
        ));
    }

    // In a file that spawns the production binary, every variable passed to any
    // command is one that function's production entry names.
    let production = |file: &str, function: Option<&str>| {
        entries.iter().find(|e| {
            e.file == file
                && function.is_none_or(|f| e.function == f)
                && matches!(e.spawns, Spawns::Production { .. })
        })
    };
    for (file, v) in hits {
        if (v.symbol != SYM_ENV && v.symbol != SYM_ENVS) || production(file, None).is_none() {
            continue;
        }
        if v.symbol == SYM_ENVS {
            problems.push(format!("[{file}] .envs( call in {}", v.context));
            continue;
        }
        let Some(name) = v.arg.as_deref() else {
            problems.push(format!(
                "[{file}] .env( call with a non-literal name in {}",
                v.context
            ));
            continue;
        };
        let listed = production(file, Some(&v.context)).is_some_and(|e| {
            matches!(e.spawns, Spawns::Production { variables, .. } if variables.contains(&name))
        });
        if !listed {
            problems.push(format!(
                "[{file}] .env(\"{name}\") in {} is not in a spawn entry's variable list",
                v.context
            ));
        }
    }
    problems
}

// ---------------------------------------------------------------------------
// Test-gated code outside tests/
// ---------------------------------------------------------------------------

/// True for an attribute that compiles its item only under test: a `cfg`
/// naming `test` anywhere (`not(test)` included, which over-reports), or a test
/// attribute such as `#[test]` and `#[tokio::test]`.
fn is_test_gate(attribute: &Group) -> bool {
    let tokens: Vec<TokenTree> = attribute.stream().into_iter().collect();
    if ident_text(tokens.first()).as_deref() == Some("cfg") {
        return names_ident(attribute.stream(), "test");
    }
    let path_end = tokens
        .iter()
        .position(|t| matches!(t, TokenTree::Group(_)))
        .unwrap_or(tokens.len());
    ident_text(tokens[..path_end].last()).as_deref() == Some("test")
}

fn names_ident(ts: TokenStream, name: &str) -> bool {
    ts.into_iter().any(|tt| match tt {
        TokenTree::Ident(id) => id == name,
        TokenTree::Group(g) => names_ident(g.stream(), name),
        _ => false,
    })
}

/// The attribute group at `tokens[i]`: `(group, inner, tokens consumed)`.
fn attribute_at(tokens: &[TokenTree], i: usize) -> Option<(&Group, bool, usize)> {
    if !is_punct(tokens.get(i), '#') {
        return None;
    }
    let inner = is_punct(tokens.get(i + 1), '!');
    let at = i + 1 + usize::from(inner);
    match tokens.get(at) {
        Some(TokenTree::Group(g)) if g.delimiter() == Delimiter::Bracket => {
            Some((g, inner, at + 1 - i))
        }
        _ => None,
    }
}

fn has_inner_test_gate(tokens: &[TokenTree]) -> bool {
    (0..tokens.len())
        .any(|i| matches!(attribute_at(tokens, i), Some((g, true, _)) if is_test_gate(g)))
}

/// How many tokens the item or statement starting at `tokens[0]` spans. An item
/// with a body ends at its brace group; everything else at the next `;`, or at
/// the end of the enclosing group. Too long over-reports; too short would miss.
fn item_extent(tokens: &[TokenTree]) -> usize {
    let mut at = 0;
    while let Some((_, _, used)) = attribute_at(tokens, at) {
        at += used;
    }
    let mut has_body = false;
    let mut k = at;
    while k < tokens.len() {
        match ident_text(tokens.get(k)).as_deref() {
            Some("pub" | "async" | "unsafe" | "default" | "extern" | "const") => k += 1,
            Some("fn" | "mod" | "impl" | "trait" | "struct" | "enum" | "union" | "macro_rules") => {
                has_body = true;
                break;
            }
            // `pub(crate)` and `extern "C"`.
            None if paren_group(tokens.get(k)).is_some()
                || matches!(tokens.get(k), Some(TokenTree::Literal(_))) =>
            {
                k += 1;
            }
            _ => break,
        }
    }
    let mut angle = 0usize;
    for (end, tt) in tokens.iter().enumerate().skip(at) {
        match tt {
            TokenTree::Punct(p) if p.as_char() == ';' && angle == 0 => return end + 1,
            TokenTree::Punct(p) if p.as_char() == '<' && has_body => angle += 1,
            TokenTree::Punct(p)
                if p.as_char() == '>' && has_body && !is_punct(tokens.get(end - 1), '-') =>
            {
                angle = angle.saturating_sub(1);
            }
            TokenTree::Group(g) if has_body && angle == 0 && g.delimiter() == Delimiter::Brace => {
                return end + 1;
            }
            _ => {}
        }
    }
    tokens.len()
}

/// Collect every test-gated item or statement, at any depth.
fn test_regions(ts: TokenStream, out: &mut Vec<TokenStream>) {
    let tokens: Vec<TokenTree> = ts.into_iter().collect();
    if has_inner_test_gate(&tokens) {
        out.push(tokens.into_iter().collect());
        return;
    }
    let mut i = 0;
    while i < tokens.len() {
        if let Some((g, false, used)) = attribute_at(&tokens, i) {
            if is_test_gate(g) {
                let end = i + item_extent(&tokens[i..]);
                out.push(tokens[i..end].iter().cloned().collect());
                i = end;
            } else {
                i += used;
            }
            continue;
        }
        if let TokenTree::Group(g) = &tokens[i] {
            test_regions(g.stream(), out);
        }
        i += 1;
    }
}

/// A `mod name;` declaration.
struct ModDecl {
    name: String,
    /// Carries `#[path]` or sits in an inline module. The resolver follows
    /// neither, so a test module declared this way fails the check.
    unsupported: bool,
    gated: bool,
}

fn mod_declarations(ts: TokenStream, inline: bool, gated: bool, out: &mut Vec<ModDecl>) {
    let tokens: Vec<TokenTree> = ts.into_iter().collect();
    let gated = gated || has_inner_test_gate(&tokens);
    let mut pending_gate = false;
    let mut pending_path = false;
    let mut i = 0;
    while i < tokens.len() {
        if let Some((g, _, used)) = attribute_at(&tokens, i) {
            pending_gate |= is_test_gate(g);
            let first = g.stream().into_iter().next();
            pending_path |= ident_text(first.as_ref()).as_deref() == Some("path");
            i += used;
            continue;
        }
        let mut ends_item = is_punct(tokens.get(i), ';');
        if ident_text(tokens.get(i)).as_deref() == Some("mod")
            && let Some(name) = ident_text(tokens.get(i + 1))
        {
            if is_punct(tokens.get(i + 2), ';') {
                out.push(ModDecl {
                    name,
                    unsupported: inline || pending_path,
                    gated: gated || pending_gate,
                });
            } else if let Some(TokenTree::Group(body)) = tokens.get(i + 2) {
                mod_declarations(body.stream(), true, gated || pending_gate, out);
                ends_item = true;
                i += 2;
            }
        } else if let TokenTree::Group(g) = &tokens[i] {
            mod_declarations(g.stream(), inline, gated || pending_gate, out);
            ends_item = g.delimiter() == Delimiter::Brace;
        }
        if ends_item {
            pending_gate = false;
            pending_path = false;
        }
        i += 1;
    }
}

/// Where rustc looks for the file of `mod name;` in `file`.
fn module_candidates(file: &Path, name: &str) -> [PathBuf; 2] {
    let parent = file.parent().unwrap_or(Path::new(""));
    // The crate root and `mod.rs` hold their children beside them.
    let beside = file
        .file_name()
        .is_some_and(|n| n == "mnemra_host.rs" || n == "mod.rs");
    let base = match file.file_stem() {
        Some(stem) if !beside => parent.join(stem),
        _ => parent.to_path_buf(),
    };
    [
        base.join(format!("{name}.rs")),
        base.join(name).join("mod.rs"),
    ]
}

/// The test-gated code in `sources` (crate-relative path to text, `tests/`
/// excluded): whole files reached through a test-gated `mod name;`, and the
/// test-gated items of every other file. Fails closed on a file that does not
/// parse, on a test module whose file it cannot find, and on one declared with
/// `#[path]` or inside an inline module.
fn test_code(sources: &BTreeMap<PathBuf, String>) -> Result<Vec<(PathBuf, TokenStream)>, String> {
    let mut streams = BTreeMap::new();
    let mut declarations = BTreeMap::new();
    for (path, text) in sources {
        if let Err(e) = syn::parse_file(text) {
            return Err(format!("{} does not parse: {e}", path.display()));
        }
        let stream: TokenStream = text
            .parse()
            .map_err(|e| format!("{} does not lex: {e}", path.display()))?;
        let mut decls = Vec::new();
        mod_declarations(stream.clone(), false, false, &mut decls);
        declarations.insert(path, decls);
        streams.insert(path, stream);
    }

    let mut whole: BTreeSet<PathBuf> = BTreeSet::new();
    loop {
        let before = whole.len();
        for (file, decls) in &declarations {
            let file_is_test = whole.contains(*file);
            for decl in decls.iter().filter(|d| d.gated || file_is_test) {
                let refuse = |what: &str| {
                    Err(format!(
                        "{}: {what} test module `{}`",
                        file.display(),
                        decl.name
                    ))
                };
                if decl.unsupported {
                    return refuse("cannot follow `#[path]` or an inline module to");
                }
                let candidates = module_candidates(file, &decl.name);
                let Some(found) = candidates.iter().find(|c| sources.contains_key(*c)) else {
                    return refuse("cannot find the file of");
                };
                whole.insert(found.clone());
            }
        }
        if whole.len() == before {
            break;
        }
    }

    let mut out = Vec::new();
    for (path, stream) in streams {
        if whole.contains(path) {
            out.push((path.clone(), stream));
        } else {
            let mut regions = Vec::new();
            test_regions(stream, &mut regions);
            out.extend(regions.into_iter().map(|r| (path.clone(), r)));
        }
    }
    Ok(out)
}

/// Every construction-rule hit in the test-gated code, as `[file] symbol`. No
/// exception applies outside `tests/`.
fn test_code_violations(code: &[(PathBuf, TokenStream)]) -> Vec<String> {
    let mut out = Vec::new();
    for (path, stream) in code {
        scan_tokens(stream.clone(), false, &mut |hit| {
            if !is_spawn_symbol(&hit.symbol) {
                out.push(format!("[{}] {}", path.display(), hit.symbol));
            }
        });
    }
    out
}

/// Every `.rs` file of the host crate outside `tests/` and `target/`.
fn crate_sources() -> BTreeMap<PathBuf, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    collect_rs_files(root, &mut files);
    files
        .into_iter()
        .filter_map(|path| {
            let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
            if rel.starts_with("tests") || rel.starts_with("target") {
                return None;
            }
            let text = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
            Some((rel, text))
        })
        .collect()
}

#[test]
fn scan_real_test_gated_code_outside_tests() {
    let code = test_code(&crate_sources()).unwrap_or_else(|e| panic!("R-0032 guard lint: {e}"));
    // Positive controls: an inline test module, and one in a file of its own.
    for known in ["auth/token.rs", "storage/postgres/connection_url/tests.rs"] {
        assert!(
            code.iter().any(|(path, _)| path == Path::new(known)),
            "the walk found no test code in {known}: it is not seeing what it guards"
        );
    }
    let violations = test_code_violations(&code);
    assert!(
        violations.is_empty(),
        "R-0032 guard lint: test-gated code outside tests/ constructs a connection or \
        reads a guarded variable:\n  {}",
        violations.join("\n  ")
    );
}

// ---------------------------------------------------------------------------
// Standing detectors: the lists cannot rot silently
// ---------------------------------------------------------------------------

/// The driver version class (a) was evaluated against. When `Cargo.lock` moves,
/// re-evaluate the driver's constructors, then record the version here.
const SQLX_EVALUATED: &str = "0.9.0";

/// The `sqlx` crates whose locked version is not exactly [`SQLX_EVALUATED`].
fn sqlx_drift(lock: &str) -> Vec<String> {
    let lock: toml::Table = lock
        .parse()
        .unwrap_or_else(|e| panic!("Cargo.lock does not parse: {e}"));
    let packages = lock
        .get("package")
        .and_then(|p| p.as_array())
        .unwrap_or_else(|| panic!("Cargo.lock has no package list"));
    ["sqlx", "sqlx-core", "sqlx-postgres"]
        .into_iter()
        .filter_map(|name| {
            let versions: Vec<&str> = packages
                .iter()
                .filter(|p| p.get("name").and_then(|n| n.as_str()) == Some(name))
                .filter_map(|p| p.get("version").and_then(|v| v.as_str()))
                .collect();
            (versions != [SQLX_EVALUATED]).then(|| {
                format!("{name}: locked {versions:?}, class (a) evaluated at {SQLX_EVALUATED}")
            })
        })
        .collect()
}

#[test]
fn class_a_was_evaluated_against_the_locked_sqlx() {
    let lock = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock");
    let text = std::fs::read_to_string(&lock)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", lock.display(), e));
    assert_eq!(sqlx_drift(&text), Vec::<String>::new());
}

#[test]
fn a_moved_or_missing_sqlx_is_drift() {
    let lock = |version: &str| {
        ["sqlx", "sqlx-core", "sqlx-postgres"]
            .map(|name| format!("[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n"))
            .concat()
    };
    assert_eq!(sqlx_drift(&lock(SQLX_EVALUATED)), Vec::<String>::new());
    assert_eq!(sqlx_drift(&lock("0.9.1")).len(), 3);
    assert_eq!(sqlx_drift("[[package]]\nname = \"x\"\n").len(), 3);
}

/// True if `sources` defines `function` in an `impl` of `type_name`.
fn defines(sources: &BTreeMap<PathBuf, String>, type_name: &str, function: &str) -> bool {
    fn in_items(items: &[Item], type_name: &str, function: &str) -> bool {
        items.iter().any(|item| match item {
            Item::Mod(m) => m
                .content
                .as_ref()
                .is_some_and(|(_, items)| in_items(items, type_name, function)),
            Item::Impl(i) => {
                let of_type = matches!(&*i.self_ty, syn::Type::Path(p)
                    if p.path.segments.last().is_some_and(|s| s.ident == type_name));
                of_type
                    && i.items
                        .iter()
                        .any(|m| matches!(m, ImplItem::Fn(f) if f.sig.ident == function))
            }
            _ => false,
        })
    }
    sources.iter().any(|(path, text)| {
        let ast = syn::parse_file(text)
            .unwrap_or_else(|e| panic!("{} does not parse: {e}", path.display()));
        in_items(&ast.items, type_name, function)
    })
}

#[test]
fn every_pool_source_resolves_to_a_function_definition() {
    let sources = crate_sources();
    assert!(!POOL_SOURCES.is_empty(), "class (b) names nothing");
    for (type_name, function) in POOL_SOURCES {
        assert!(
            defines(&sources, type_name, function),
            "class (b) names {type_name}::{function}, which no file under \
            libs/mnemra-host/ defines: update POOL_SOURCES in the change that renames it"
        );
    }
    assert!(!defines(&sources, "EmbeddedEngine", "no_such_function"));
}

// ---------------------------------------------------------------------------
// Fixture source strings
// ---------------------------------------------------------------------------

/// Top-level fn constructing the engine directly via the path-call form.
/// Baseline violation shape — must be caught.
const VIOLATION_TOP_LEVEL_PATH_CALL_FIXTURE: &str = r#"
struct EmbeddedEngine;
impl EmbeddedEngine {
    async fn start() -> Result<Self, ()> { Ok(EmbeddedEngine) }
}

async fn boot_directly() {
    let _engine = EmbeddedEngine::start().await;
}
"#;

/// `start_embedded` via the path-call (associated-fn) form.
const VIOLATION_START_EMBEDDED_PATH_CALL_FIXTURE: &str = r#"
struct PostgresStorage;
impl PostgresStorage {
    async fn start_embedded() -> Result<Self, ()> { Ok(PostgresStorage) }
}

async fn boot_storage() {
    let _s = PostgresStorage::start_embedded().await.unwrap();
}
"#;

/// `start_embedded` via the method-call form (`x.start_embedded()`), where
/// the symbol is a bare ident after a `.` rather than a path segment.
const VIOLATION_START_EMBEDDED_METHOD_CALL_FIXTURE: &str = r#"
struct Factory;
impl Factory {
    async fn start_embedded(&self) -> Result<(), ()> { Ok(()) }
}

async fn boot_via_method(f: Factory) {
    f.start_embedded().await.unwrap();
}
"#;

/// `postgresql_embedded` referenced as a crate/module path segment.
const VIOLATION_POSTGRESQL_EMBEDDED_FIXTURE: &str = r#"
mod postgresql_embedded {
    pub struct PostgreSql;
    impl PostgreSql {
        pub fn new() -> Self { PostgreSql }
    }
}

fn boot_raw() {
    let _pg = postgresql_embedded::PostgreSql::new();
}
"#;

/// Construction inside an `impl` method (not a top-level free fn) — the
/// exact gap the precedent's top-level-only `Item::Fn` walk would miss.
const VIOLATION_IMPL_METHOD_FIXTURE: &str = r#"
struct EmbeddedEngine;
impl EmbeddedEngine {
    async fn start() -> Result<Self, ()> { Ok(EmbeddedEngine) }
}

struct Harness;
impl Harness {
    async fn boot(&self) {
        let _engine = EmbeddedEngine::start().await;
    }
}
"#;

/// Construction inside a nested item — a `mod` block nested under a
/// top-level item, exercising `Item::Mod` recursion.
const VIOLATION_NESTED_MOD_FIXTURE: &str = r#"
mod fixtures {
    struct PostgresStorage;
    impl PostgresStorage {
        async fn start_embedded() -> Result<Self, ()> { Ok(PostgresStorage) }
    }

    pub async fn boot() {
        let _s = PostgresStorage::start_embedded().await.unwrap();
    }
}
"#;

/// Construction inside a fn locally-defined inside another fn's body —
/// exercises the nested-item arm of `attribute_block` (keyed by `inner`).
const VIOLATION_LOCALLY_NESTED_FN_FIXTURE: &str = r#"
struct EmbeddedEngine;
impl EmbeddedEngine {
    async fn start() -> Result<Self, ()> { Ok(EmbeddedEngine) }
}

async fn outer() {
    async fn inner() {
        let _engine = EmbeddedEngine::start().await;
    }
    inner().await;
}
"#;

/// Construction hidden inside macro invocation token streams (F3) — both the
/// bare-statement form (`Stmt::Macro`) and the expression form nested inside
/// a `let` binding (`Expr::Macro`). The realistic future path this guards
/// against: `futures::join!(EmbeddedEngine::start(), …)`, `tokio::select!`,
/// or a similar third-party macro wrapping a real construction call.
const VIOLATION_MACRO_INVOCATION_FIXTURE: &str = r#"
struct EmbeddedEngine;
impl EmbeddedEngine {
    async fn start() -> Result<Self, ()> { Ok(EmbeddedEngine) }
}

async fn other() {}

async fn boot_via_macro_statement() {
    futures::join!(EmbeddedEngine::start(), other());
}

async fn boot_via_macro_expr() {
    let _joined = futures::join!(EmbeddedEngine::start(), other());
}
"#;

/// Negative control for F3 (obligation iii through the new macro path): a
/// macro invocation whose argument is a string *literal* containing the
/// forbidden symbol text — `assert_eq!(s, "start_embedded")` — must NOT
/// match. `scan_tokens` only matches `TokenTree::Ident`, never
/// `TokenTree::Literal`, so obligation (iii) holds inside macro arguments
/// too. Paired with a real violation for the same non-vacuity reason as the
/// top-level obligation tests below.
const MACRO_STRING_LITERAL_MENTION_WITH_REAL_VIOLATION_FIXTURE: &str = r#"
struct EmbeddedEngine;
impl EmbeddedEngine {
    async fn start() -> Result<Self, ()> { Ok(EmbeddedEngine) }
}

fn check_symbol_name(s: &str) {
    assert_eq!(s, "start_embedded");
}

async fn real_violation() {
    let _engine = EmbeddedEngine::start().await;
}
"#;

/// Construction referenced from an associated-const initializer inside an
/// `impl` block, and from a trait default-const's value expression (F6) —
/// symmetric with the existing top-level `Item::Const`/`Item::Static`
/// coverage, which associated consts previously lacked.
const VIOLATION_ASSOC_CONST_FIXTURE: &str = r#"
struct Harness;
impl Harness {
    const MARKER: fn() = postgresql_embedded::marker;
}

trait Bootable {
    const DEFAULT_MARKER: fn() = postgresql_embedded::marker;
}
"#;

/// A compliant fixture: acquires the engine through the fixture accessor
/// pattern (mirrors real `shared_engine::shared_engine()` usage) — no
/// forbidden symbol appears. Proves the lint doesn't false-positive on the
/// sanctioned acquisition path.
const COMPLIANT_FIXTURE_ACCESSOR_FIXTURE: &str = r#"
mod shared_engine {
    pub struct EmbeddedEngine;
    pub async fn shared_engine() -> &'static EmbeddedEngine {
        unimplemented!()
    }
}

async fn get_engine() {
    let _engine = shared_engine::shared_engine().await;
}
"#;

/// Negative control (obligation i): an ordinary `//` comment mentions all
/// three forbidden symbols. Paired with a REAL, differently-shaped
/// violation in the same fixture so the assertion proves narrowness (the
/// comment is excluded) rather than vacuity (an unconditional empty Vec
/// would also make a comment-only fixture "pass").
const COMMENT_ONLY_MENTION_WITH_REAL_VIOLATION_FIXTURE: &str = r#"
// This comment mentions EmbeddedEngine::start, start_embedded, and
// postgresql_embedded — the lint must NOT match text inside a `//` comment.

struct EmbeddedEngine;
impl EmbeddedEngine {
    async fn start() -> Result<Self, ()> { Ok(EmbeddedEngine) }
}

async fn real_violation() {
    let _engine = EmbeddedEngine::start().await;
}
"#;

/// Negative control (obligation ii): both a module-level `//!` doc comment
/// and an item-level `///` doc comment mention the forbidden symbols — both
/// desugar to `#[doc = "..."]` attributes, which the scanner never reads.
/// Paired with a real violation for the same non-vacuity reason as above.
const DOC_COMMENT_MENTION_WITH_REAL_VIOLATION_FIXTURE: &str = r#"
//! Module doc: mentions start_embedded and postgresql_embedded and
//! EmbeddedEngine::start in prose. Desugars to #[doc = "..."] attributes —
//! must NOT match.

/// Item doc: also mentions EmbeddedEngine::start here. Must NOT match either.
fn documented_noop() {
    let _ = 1 + 1;
}

fn real_violation() {
    let _pg = postgresql_embedded::PostgreSql::new();
}
"#;

/// Negative control (obligation iii): string literals contain the forbidden
/// symbol text verbatim. Paired with a real violation. This is also the
/// direct counter-proof against a `contains`-based text match (which the
/// precedent's technique uses and this lint deliberately does not) — a
/// `contains` scan would flag every string here; the token walk must not.
const STRING_LITERAL_MENTION_WITH_REAL_VIOLATION_FIXTURE: &str = r#"
fn holds_symbol_names_as_strings() {
    let _a = "EmbeddedEngine::start";
    let _b = "start_embedded";
    let _c = "postgresql_embedded";
}

async fn real_violation() {
    start_embedded().await.unwrap();
}
"#;

// ---------------------------------------------------------------------------
// Fixture tests
// ---------------------------------------------------------------------------

#[test]
fn top_level_path_call_construction_is_caught() {
    let violations = run_lint(VIOLATION_TOP_LEVEL_PATH_CALL_FIXTURE);
    assert!(
        violations
            .iter()
            .any(|v| v.symbol == "EmbeddedEngine::start"),
        "must catch EmbeddedEngine::start() at top level; got {violations:?}"
    );
}

#[test]
fn start_embedded_path_call_construction_is_caught() {
    let violations = run_lint(VIOLATION_START_EMBEDDED_PATH_CALL_FIXTURE);
    assert!(
        violations.iter().any(|v| v.symbol == "start_embedded"),
        "must catch PostgresStorage::start_embedded() (path-call form); got {violations:?}"
    );
}

#[test]
fn start_embedded_method_call_construction_is_caught() {
    let violations = run_lint(VIOLATION_START_EMBEDDED_METHOD_CALL_FIXTURE);
    assert!(
        violations.iter().any(|v| v.symbol == "start_embedded"),
        "must catch x.start_embedded() (method-call form, not just path-call); got {violations:?}"
    );
}

#[test]
fn postgresql_embedded_reference_is_caught() {
    let violations = run_lint(VIOLATION_POSTGRESQL_EMBEDDED_FIXTURE);
    assert!(
        violations.iter().any(|v| v.symbol == "postgresql_embedded"),
        "must catch postgresql_embedded::PostgreSql::new(); got {violations:?}"
    );
}

#[test]
fn construction_inside_impl_method_is_caught() {
    let violations = run_lint(VIOLATION_IMPL_METHOD_FIXTURE);
    assert!(
        violations
            .iter()
            .any(|v| v.symbol == "EmbeddedEngine::start" && v.context.contains("boot")),
        "must catch construction inside an impl method, not just top-level fns \
        (the precedent's top-level-only Item::Fn walk misses this); got {violations:?}"
    );
}

#[test]
fn construction_inside_nested_mod_item_is_caught() {
    let violations = run_lint(VIOLATION_NESTED_MOD_FIXTURE);
    assert!(
        violations.iter().any(|v| v.symbol == "start_embedded"),
        "must catch construction inside a nested `mod` item; got {violations:?}"
    );
}

#[test]
fn construction_inside_locally_nested_fn_is_caught() {
    let violations = run_lint(VIOLATION_LOCALLY_NESTED_FN_FIXTURE);
    assert!(
        violations
            .iter()
            .any(|v| v.symbol == "EmbeddedEngine::start"),
        "must catch construction inside a fn nested inside another fn's body; got {violations:?}"
    );
}

#[test]
fn construction_inside_macro_invocation_is_caught() {
    // A real construction inside a `futures::join!`/`tokio::select!`-shaped
    // macro, in statement and expression position, is found by the token walk.
    let violations = run_lint(VIOLATION_MACRO_INVOCATION_FIXTURE);
    let hits: Vec<&LintViolation> = violations
        .iter()
        .filter(|v| v.symbol == "EmbeddedEngine::start")
        .collect();
    assert_eq!(
        hits.len(),
        2,
        "must catch EmbeddedEngine::start() inside both a bare macro-invocation \
        statement (Stmt::Macro) and a macro invocation used as an expression \
        (Expr::Macro), e.g. futures::join!(EmbeddedEngine::start(), ...); \
        got {violations:?}"
    );
    assert!(
        hits.iter()
            .any(|v| v.context.contains("boot_via_macro_statement")),
        "must catch the Stmt::Macro form; got {hits:?}"
    );
    assert!(
        hits.iter()
            .any(|v| v.context.contains("boot_via_macro_expr")),
        "must catch the Expr::Macro form; got {hits:?}"
    );
}

#[test]
fn macro_argument_string_literal_mention_does_not_match_but_real_violation_still_caught() {
    // F3 obligation-(iii) regression proof: the macro token-walk must not
    // match Literal tokens, only Ident tokens.
    let violations = run_lint(MACRO_STRING_LITERAL_MENTION_WITH_REAL_VIOLATION_FIXTURE);
    assert_eq!(
        violations.len(),
        1,
        "assert_eq!(s, \"start_embedded\") must not match through the macro \
        token-walk (obligation iii — Literal tokens are never inspected); \
        exactly the real `real_violation` construction must be caught; \
        got {violations:?}"
    );
    assert_eq!(violations[0].symbol, "EmbeddedEngine::start");
    assert!(violations[0].context.contains("real_violation"));
}

#[test]
fn construction_inside_assoc_const_initializer_is_caught() {
    // F6: ImplItem::Const / TraitItem::Const bodies, symmetric with the
    // existing top-level Item::Const / Item::Static coverage.
    let violations = run_lint(VIOLATION_ASSOC_CONST_FIXTURE);
    let hits: Vec<&LintViolation> = violations
        .iter()
        .filter(|v| v.symbol == "postgresql_embedded")
        .collect();
    assert_eq!(
        hits.len(),
        2,
        "must catch postgresql_embedded referenced from both an impl \
        associated-const initializer (MARKER) and a trait default-const \
        value expression (DEFAULT_MARKER); got {violations:?}"
    );
    assert!(
        hits.iter().any(|v| v.context == "MARKER"),
        "must catch the ImplItem::Const initializer; got {hits:?}"
    );
    assert!(
        hits.iter().any(|v| v.context == "DEFAULT_MARKER"),
        "must catch the TraitItem::Const default-value expression; got {hits:?}"
    );
}

#[test]
fn compliant_fixture_accessor_usage_passes() {
    let violations = run_lint(COMPLIANT_FIXTURE_ACCESSOR_FIXTURE);
    assert!(
        violations.is_empty(),
        "must NOT flag acquisition through the fixture accessor pattern; got {violations:?}"
    );
}

#[test]
fn ordinary_comment_mention_does_not_match_but_real_violation_still_caught() {
    // Obligation (i). Non-vacuity: this fixture pairs the comment with a real
    // violation. A lint that matched nothing at all would still "pass" a
    // bare comment-only fixture — asserting exactly one match (the real one)
    // rules that out.
    let violations = run_lint(COMMENT_ONLY_MENTION_WITH_REAL_VIOLATION_FIXTURE);
    assert_eq!(
        violations.len(),
        1,
        "the // comment must not match (obligation i); exactly the real \
        `real_violation` construction must be caught — zero matches would be \
        vacuous, more than one means the comment leaked through; got {violations:?}"
    );
    assert_eq!(violations[0].symbol, "EmbeddedEngine::start");
    assert!(violations[0].context.contains("real_violation"));
}

#[test]
fn doc_comment_mention_does_not_match_but_real_violation_still_caught() {
    // Obligation (ii). Same non-vacuity shape as the comment test above.
    let violations = run_lint(DOC_COMMENT_MENTION_WITH_REAL_VIOLATION_FIXTURE);
    assert_eq!(
        violations.len(),
        1,
        "module-level //! and item-level /// doc comments must not match \
        (obligation ii — they desugar to #[doc = \"...\"] attributes); \
        exactly the real `real_violation` construction must be caught; got {violations:?}"
    );
    assert_eq!(violations[0].symbol, "postgresql_embedded");
    assert!(violations[0].context.contains("real_violation"));
}

#[test]
fn string_literal_mention_does_not_match_but_real_violation_still_caught() {
    // Obligation (iii). Same non-vacuity shape. Also the direct counter-proof
    // against the precedent's contains()-based technique: a text scan would
    // flag all three string literals here; the token walk must not.
    let violations = run_lint(STRING_LITERAL_MENTION_WITH_REAL_VIOLATION_FIXTURE);
    assert_eq!(
        violations.len(),
        1,
        "string-literal contents must not match (obligation iii); exactly the \
        real `real_violation` construction must be caught, not the three \
        string literals holding the symbol names as text; got {violations:?}"
    );
    assert_eq!(violations[0].symbol, "start_embedded");
    assert!(violations[0].context.contains("real_violation"));
}

/// Item-position macro invocation (`thread_local!`) — the realistic vector the
/// old AST-position walk left open.
const ITEM_MACRO_FIXTURE: &str = r#"
thread_local! { static X: u32 = EmbeddedEngine::start(); }
"#;

/// Macro invocations inside an `impl` block and a `trait` block.
const IMPL_AND_TRAIT_MACRO_FIXTURE: &str = r#"
struct Harness;
impl Harness {
    boot_macro!(EmbeddedEngine::start());
}
trait Bootable {
    trait_boot_macro!(start_embedded());
}
"#;

/// A `use` of the crate, plus a later construction through the imported name.
/// The `use` is the hit; the bare `PostgreSQL::default()` is not a matched
/// symbol (alias boundary, file doc).
const USE_PATH_FIXTURE: &str = r#"
use postgresql_embedded::PostgreSQL;

fn boot() {
    let _pg = PostgreSQL::default();
}
"#;

/// Type positions: a `let` annotation and a return type.
const TYPE_POSITION_FIXTURE: &str = r#"
fn annotated() {
    let _e: postgresql_embedded::PostgreSQL = make();
}

fn returns_it() -> postgresql_embedded::PostgreSQL {
    make()
}
"#;

/// Qualified-self call.
const QUALIFIED_SELF_FIXTURE: &str = r#"
async fn boot() {
    let _e = <EmbeddedEngine>::start().await;
}
"#;

/// Construction inside a locally-defined `macro_rules!` body.
const MACRO_RULES_BODY_FIXTURE: &str = r#"
macro_rules! boot_engine {
    () => {
        EmbeddedEngine::start()
    };
}
"#;

/// Negative: the symbols in an `///` doc comment, a `//!` doc comment, a
/// `#[doc]` attribute, another attribute carrying the idents, an inner
/// attribute, and string literals — plus one real violation so a scanner that
/// matches nothing cannot pass.
const NEGATIVE_POSITIONS_WITH_REAL_VIOLATION_FIXTURE: &str = r##"
//! Inner doc mentions EmbeddedEngine::start and postgresql_embedded.
#![allow(unused, reason = "start_embedded")]

/// Outer doc mentions start_embedded and EmbeddedEngine::start.
#[doc = "postgresql_embedded EmbeddedEngine::start"]
#[cfg_attr(test, my_attr(start_embedded, postgresql_embedded))]
fn documented() {
    let _a = "EmbeddedEngine::start";
    let _b = r#"start_embedded postgresql_embedded"#;
}

fn real_violation() {
    let _e = EmbeddedEngine::start();
}
"##;

fn hits(source: &str) -> Vec<(String, String)> {
    run_lint(source)
        .into_iter()
        .map(|v| (v.symbol, v.context))
        .collect()
}

fn hit(symbol: &str, context: &str) -> (String, String) {
    (symbol.to_string(), context.to_string())
}

const RAW_IDENT_FIXTURE: &str = r#"
fn raw() {
    let _a = r#start_embedded();
    let _b = EmbeddedEngine::r#start();
    let _c = r#postgresql_embedded::X;
}
"#;

#[test]
fn raw_identifiers_are_normalised_and_caught() {
    assert_eq!(
        hits(RAW_IDENT_FIXTURE),
        vec![
            hit(SYM_START_EMBEDDED, "raw"),
            hit(SYM_ENGINE_START, "raw"),
            hit(SYM_PG_EMBEDDED, "raw"),
        ]
    );
}

#[test]
fn reconcile_is_wired_into_run_lint() {
    // A no-op attributor places nothing; every detected hit must surface as
    // unattributed. Deleting the `reconcile` call from `run_lint_with` turns
    // this red.
    fn noop(_: &syn::File, _: &mut Vec<LintViolation>) {}
    let got = run_lint_with(MACRO_RULES_BODY_FIXTURE, noop).expect("fixture parses");
    assert_eq!(
        got,
        vec![LintViolation::new(SYM_ENGINE_START, UNATTRIBUTED_CONTEXT)]
    );
    let got = run_lint_with(RAW_IDENT_FIXTURE, noop).expect("fixture parses");
    assert_eq!(
        got,
        vec![
            LintViolation::new(SYM_ENGINE_START, UNATTRIBUTED_CONTEXT),
            LintViolation::new(SYM_START_EMBEDDED, UNATTRIBUTED_CONTEXT),
            LintViolation::new(SYM_PG_EMBEDDED, UNATTRIBUTED_CONTEXT),
        ]
    );
    let whole = [NoMigrateEntry::WholeBinary { binary: "b" }];
    assert!(
        got.iter().all(|v| !is_excepted(&whole, "b", v)),
        "a WholeBinary entry must not except unattributed hits"
    );
}

#[test]
fn unparseable_source_is_an_error_not_a_pass() {
    assert!(try_lint("fn broken( {").is_err());
}

#[test]
fn item_position_macro_is_caught_keyed_by_macro_name() {
    assert_eq!(
        hits(ITEM_MACRO_FIXTURE),
        vec![hit(SYM_ENGINE_START, "thread_local")]
    );
}

#[test]
fn impl_and_trait_position_macros_are_caught_keyed_by_macro_name() {
    assert_eq!(
        hits(IMPL_AND_TRAIT_MACRO_FIXTURE),
        vec![
            hit(SYM_ENGINE_START, "boot_macro"),
            hit(SYM_START_EMBEDDED, "trait_boot_macro"),
        ]
    );
}

#[test]
fn use_of_postgresql_embedded_is_caught_keyed_use() {
    assert_eq!(hits(USE_PATH_FIXTURE), vec![hit(SYM_PG_EMBEDDED, "<use>")]);
}

#[test]
fn type_position_references_are_caught_keyed_by_enclosing_fn() {
    assert_eq!(
        hits(TYPE_POSITION_FIXTURE),
        vec![
            hit(SYM_PG_EMBEDDED, "annotated"),
            hit(SYM_PG_EMBEDDED, "returns_it"),
        ]
    );
}

#[test]
fn qualified_self_construction_is_caught() {
    assert_eq!(
        hits(QUALIFIED_SELF_FIXTURE),
        vec![hit(SYM_ENGINE_START, "boot")]
    );
}

#[test]
fn macro_rules_body_construction_is_caught_keyed_by_macro_name() {
    assert_eq!(
        hits(MACRO_RULES_BODY_FIXTURE),
        vec![hit(SYM_ENGINE_START, "boot_engine")]
    );
}

#[test]
fn doc_comments_attributes_and_literals_never_match_but_real_violation_does() {
    assert_eq!(
        hits(NEGATIVE_POSITIONS_WITH_REAL_VIOLATION_FIXTURE),
        vec![hit(SYM_ENGINE_START, "real_violation")]
    );
}

#[test]
fn unattributed_hit_is_a_violation_no_exception_can_match() {
    // A hit the whole-file walk saw but the AST partition did not place.
    let mut violations = Vec::new();
    reconcile(&[SYM_ENGINE_START], &mut violations);
    assert_eq!(
        violations,
        vec![LintViolation::new(SYM_ENGINE_START, UNATTRIBUTED_CONTEXT)]
    );
    let whole = [NoMigrateEntry::WholeBinary { binary: "b" }];
    assert!(
        !is_excepted(
            &whole,
            "b",
            &LintViolation::new(SYM_ENGINE_START, UNATTRIBUTED_CONTEXT)
        ),
        "a WholeBinary entry must not except an unattributed hit"
    );
    assert!(
        is_excepted(&whole, "b", &LintViolation::new(SYM_ENGINE_START, "any_fn")),
        "control: it does except a keyed one"
    );
}

#[test]
#[should_panic(expected = "the partition and the detector disagree")]
fn attribution_surplus_over_detection_panics() {
    let mut violations = vec![LintViolation::new(SYM_ENGINE_START, "f")];
    reconcile(&[], &mut violations);
}

// ---------------------------------------------------------------------------
// Self-flag check — the lint must not flag its own fixture literals
// ---------------------------------------------------------------------------

/// The check does not self-flag on its own literal symbol references
/// (Test Expectations). This file's fixture consts above are string
/// literals containing the forbidden symbol text, and its matcher code
/// contains string comparisons like `name == SYM_START_EMBEDDED` against
/// consts — fixtures are `Literal` tokens, never inspected as identifiers
/// (obligation iii), so scanning this file's own source must return zero
/// violations. Independent
/// of `scan_real_test_tree_no_engine_construction_outside_fixture` below
/// (which legitimately finds violations elsewhere in the tree) — this test
/// scans only this one file and must always stay green.
#[test]
fn lint_does_not_self_flag_on_its_own_fixture_literals() {
    let path = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR")))
        .join("tests/lint_engine_construction.rs");
    let src = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
    let violations = run_lint(&src);
    assert!(
        violations.is_empty(),
        "the lint must not self-flag on its own fixture string-literal symbol \
        references or its own string-comparison matcher code (obligation iii); \
        found: {violations:?}"
    );

    // F9 non-vacuity: prove the empty result above isn't from a lint that
    // catches nothing. Append a real, differently-shaped violation to this
    // file's own source (in memory only — never written to disk) and confirm
    // it IS caught, so this test fails in both directions like the three
    // obligation tests above.
    let mut src_with_planted_violation = src.clone();
    src_with_planted_violation.push_str(
        "\nasync fn self_flag_non_vacuity_probe() { \
        let _e = EmbeddedEngine::start().await; }\n",
    );
    let probe_violations = run_lint(&src_with_planted_violation);
    assert!(
        probe_violations
            .iter()
            .any(|v| v.symbol == "EmbeddedEngine::start"
                && v.context == "self_flag_non_vacuity_probe"),
        "non-vacuity check: a real violation deliberately appended to this \
        file's own source must be caught — if it isn't, the assertion above \
        is vacuously passing rather than proving obligation (iii); got \
        {probe_violations:?}"
    );
}

// ---------------------------------------------------------------------------
// Production scan: real files under libs/mnemra-host/tests/
// ---------------------------------------------------------------------------

/// Path (relative to `tests/`) of the one legitimate construction site — the
/// shared-engine fixture module itself. Excluded from the scan by path, not
/// by name-list, since it is not a "caller" being excepted; it IS the
/// fixture.
const FIXTURE_MODULE_RELATIVE_PATH: &str = "common/shared_engine.rs";

/// Recursively collect every `.rs` file under `dir`.
fn collect_rs_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let entries = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("cannot read dir {}: {}", dir.display(), e));
    for entry in entries {
        let entry = entry.expect("dir entry read failed");
        let path = entry.path();
        if path.is_dir() {
            collect_rs_files(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

/// The guard over the real `libs/mnemra-host/tests/` tree. Scans every `.rs`
/// file (recursively — a standing guard must cover files added after this lint
/// lands, not an enumerated list someone has to remember to update). The
/// fixture module is excluded from the construction rules by path, and held to
/// the spawn allowlist with every other file. Exceptions apply per site, not
/// per file, so a function-granular entry excepts only its named function.
///
/// Invariants closed against silent-failure classes rather than accepted as
/// documented limitations: (F7) `files` is count-pinned EXACTLY (the repo's
/// count-pin convention) so a near-empty or silently-shrunk collection can't
/// pass green having scanned less; (F5) file stems (the no-migrate matching
/// key) are asserted unique, so a new `tests/common/<stem>.rs` can't
/// silently inherit an unrelated `WholeBinary` exemption; (F2) every
/// `Function` and sentinel entry's suppression count is asserted `== 1` — 0
/// means the entry rotted, >1 means the matching key collided and the
/// exception silently widened; (L5) every no-migrate entry has a minimum
/// suppression count (`suppression_bounds`) so a renamed file fails loudly
/// instead of leaving a stem-keyed exception waiting for a future file of that
/// name.
#[test]
fn scan_real_test_tree_no_engine_construction_outside_fixture() {
    let tests_dir = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"))).join("tests");
    let mut files = Vec::new();
    collect_rs_files(&tests_dir, &mut files);
    files.sort();

    // F7: exact count pin, mirroring the project's own count-pin convention
    // (PG_TEST_FLAGS/NONPG_TEST_FLAGS). Adding or removing a `.rs` file under
    // tests/ means bumping this pin in the same commit; a drift in either
    // direction is a scan whose population changed without anyone saying so.
    const EXPECTED_TEST_FILE_COUNT: usize = 64;
    assert_eq!(
        files.len(),
        EXPECTED_TEST_FILE_COUNT,
        "R-0032 guard lint's tests/ file collection is {} files, pinned at {} — \
        bump EXPECTED_TEST_FILE_COUNT in the same commit that adds or removes a \
        .rs file under tests/",
        files.len(),
        EXPECTED_TEST_FILE_COUNT
    );

    // F5: no-migrate keys are file stems (NoMigrateEntry's `binary` field),
    // not full paths. A new tests/common/<stem>.rs sharing a stem with a
    // WholeBinary-excepted top-level binary would silently inherit that
    // binary's whole-file exemption. Fail loud on any stem collision rather
    // than let it ride quietly.
    {
        let mut stems: Vec<&str> = files
            .iter()
            .filter_map(|p| p.file_stem().and_then(|s| s.to_str()))
            .collect();
        stems.sort_unstable();
        if let Some(w) = stems.windows(2).find(|w| w[0] == w[1]) {
            panic!(
                "two files under tests/ share the file stem \"{}\" — the R-0030 \
                no-migrate set keys exceptions by file stem, so this pairing \
                would let one file silently inherit the other's exception. \
                Rename one file (see F5, dispatch 1713 review) before adding \
                this pairing.",
                w[0]
            );
        }
    }

    let mut all_violations: Vec<(String, LintViolation)> = Vec::new();
    let mut spawn_hits: Vec<(String, LintViolation)> = Vec::new();
    // F2/L5: per-entry suppression counts, checked below.
    let mut suppressed: Vec<usize> = vec![0; NO_MIGRATE_SET.len()];
    let mut sentinel_sites: Vec<usize> = vec![0; SENTINELS.len()];

    for path in &files {
        let rel = path.strip_prefix(&tests_dir).unwrap_or(path);
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");

        let src = std::fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
        let found =
            try_lint(&src).unwrap_or_else(|e| panic!("R-0032 guard lint: {} {e}", path.display()));
        for v in found {
            if fixture_exempts(&rel_str, &v) {
                continue;
            }
            if is_spawn_symbol(&v.symbol) {
                spawn_hits.push((rel_str.clone(), v));
                continue;
            }
            if let Some(i) = NO_MIGRATE_SET
                .iter()
                .position(|e| is_excepted(std::slice::from_ref(e), stem, &v))
            {
                suppressed[i] += 1;
                continue; // R-0030 no-migrate set: whole-binary or function-granular
            }
            if admit_by_sentinel(SENTINELS, &mut sentinel_sites, &rel_str, &v) {
                continue;
            }
            all_violations.push((rel_str.clone(), v));
        }
    }

    let mut problems: Vec<String> = all_violations
        .iter()
        .map(|(file, v)| format!("[{file}] {} (in {})", v.symbol, v.context))
        .collect();
    problems.extend(sentinel_problems(
        SENTINELS,
        SENTINEL_COUNT,
        &sentinel_sites,
    ));
    problems.extend(spawn_problems(
        &spawn_hits,
        SPAWN_ALLOWLIST,
        SPAWN_SITE_COUNT,
        INTERIM_INHERITING_SPAWNS,
    ));
    assert!(
        problems.is_empty(),
        "R-0032 guard lint: {} problem(s):\n  {}\n\n\
        A test reaches a database through the shared fixture. Route a genuine \
        need for another path to the owning spec, or get a maintainer-approved \
        exception entry — do not except it away unilaterally here.",
        problems.len(),
        problems.join("\n  ")
    );

    for (i, e) in NO_MIGRATE_SET.iter().enumerate() {
        assert!(
            files
                .iter()
                .any(|p| p.file_stem().and_then(|s| s.to_str()) == Some(e.binary())),
            "no-migrate entry {e:?} names a binary with no file under tests/ — the \
            file was renamed or removed; update or remove the entry"
        );
        let (min, max) = suppression_bounds(e);
        assert!(
            (min..=max).contains(&suppressed[i]),
            "no-migrate entry {e:?} suppressed {} site(s), outside its bounds \
            {min}..={max} — the file was renamed, the construction migrated, or \
            new sites appeared; update or remove the entry (a stem-keyed \
            exception with no site is waiting for a future file of that name)",
            suppressed[i]
        );
        if let NoMigrateEntry::Function { binary, function } = e {
            assert_eq!(
                suppressed[i], 1,
                "Function exception {binary}::{function} must except exactly ONE \
                construction site: 0 means the entry has rotted (typo, or the site \
                was migrated — remove it); >1 means the bare-identifier matching \
                key has collided and the exception has silently widened (split the \
                file or rename, per no_migrate_set.rs's matching-key doc)"
            );
        }
    }
}

/// Inclusive (min, max) number of sites each no-migrate entry must suppress
/// on the real tree (L5, so a renamed file fails loudly). The exhaustive
/// match means a new entry shape must state its bounds here.
/// - `startup_run_full`: EXACTLY 0. It exercises production bootstrap
///   (`mnemra_host::run_with`), whose engine construction lives in
///   `libs/mnemra-host/src/`, outside this scan; a site appearing there means
///   the entry's rationale no longer holds. Its stem must still exist (checked
///   by the caller), so a rename cannot leave a stem-keyed exception waiting.
/// - Other `WholeBinary`: at least 1.
/// - `Function`: exactly 1 (a second site means the bare-ident key collided).
fn suppression_bounds(entry: &NoMigrateEntry) -> (usize, usize) {
    match entry {
        NoMigrateEntry::WholeBinary {
            binary: "startup_run_full",
        } => (0, 0),
        NoMigrateEntry::WholeBinary { .. } => (1, usize::MAX),
        NoMigrateEntry::Function { .. } => (1, 1),
    }
}

/// Binaries that appear in both a `WholeBinary` and a `Function` entry. A
/// `Function` entry beside a `WholeBinary` for the same binary is dead — the
/// whole-binary entry already excepts everything — and is the way a
/// function-granular ruling gets silently widened by appending one line.
fn mixed_granularity_binaries(entries: &[NoMigrateEntry]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = entries
        .iter()
        .filter_map(|e| match e {
            NoMigrateEntry::Function { binary, .. } => Some(*binary),
            NoMigrateEntry::WholeBinary { .. } => None,
        })
        .filter(|b| {
            entries
                .iter()
                .any(|e| matches!(e, NoMigrateEntry::WholeBinary { binary } if binary == b))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// M2: no binary may be both whole-binary and function-excepted in the real
/// register. Fixture-local lists prove the detector fires.
#[test]
fn no_binary_is_both_whole_binary_and_function_excepted() {
    assert_eq!(
        mixed_granularity_binaries(NO_MIGRATE_SET),
        Vec::<&str>::new(),
        "a binary has both a WholeBinary and a Function entry in NO_MIGRATE_SET"
    );
    let seeded = [
        NoMigrateEntry::Function {
            binary: "coordination_schema",
            function: "f",
        },
        NoMigrateEntry::WholeBinary {
            binary: "coordination_schema",
        },
        NoMigrateEntry::WholeBinary { binary: "other" },
    ];
    assert_eq!(
        mixed_granularity_binaries(&seeded),
        vec!["coordination_schema"],
        "control: the detector must flag a seeded mixed pair"
    );
}

/// Permanent pin for Peter's 2026-07-18 ruling (see `no_migrate_set.rs`'s
/// "AMENDMENT 2026-07-18" doc): `coordination_schema`'s exception MUST stay
/// function-granular (F1, dispatch 1713 review). Before this test, nothing
/// executable asserted the real `NO_MIGRATE_SET` shape — flipping the entry
/// to `WholeBinary` left every other test green (the mechanism test below
/// uses a fixture-local list, deliberately independent of the production
/// set), silently reverting the ruling and reopening the blind spot to the
/// file's other 15 sites.
#[test]
fn coordination_schema_exception_stays_function_granular() {
    assert!(
        NO_MIGRATE_SET.contains(&NoMigrateEntry::Function {
            binary: "coordination_schema",
            function: "coordination_migrations_idempotent_and_tables_present_after_reinit",
        }),
        "the coordination_schema exception must stay function-granular (T6 amendment \
        2026-07-18, Peter-approved) — a WholeBinary entry here would blind the guard \
        to the file's other 15 fixture-based sites; got {NO_MIGRATE_SET:?}"
    );
}

// ---------------------------------------------------------------------------
// Anti-vacuity regression: function-granular exception stays narrow
// ---------------------------------------------------------------------------

/// Permanent regression proof for the T6 amendment (dispatch 1708,
/// 2026-07-18): a `NoMigrateEntry::Function` exception must except ONLY the
/// named function, never blind the guard to other construction sites in the
/// same binary. This is the exact failure a whole-binary exception for
/// `coordination_schema` would have caused (see the file-level doc comment)
/// and the thing a future function-granular entry could silently regress
/// into if `is_excepted`/`NoMigrateEntry::excepts` were ever loosened to
/// match on binary alone.
///
/// Deliberately uses a fixture-local `NoMigrateEntry` list, not the real
/// `NO_MIGRATE_SET` — this proves the exception-check MECHANISM stays
/// narrow, independent of what's currently in the production list (which
/// today has no second construction site in `coordination_schema.rs` to
/// exercise this against).
#[test]
fn function_granular_exception_leaves_other_violations_in_same_binary_flagged() {
    const FIXTURE: &str = r#"
struct EmbeddedEngine;
impl EmbeddedEngine {
    async fn start() -> Result<Self, ()> { Ok(EmbeddedEngine) }
}

async fn excepted_reinit_fn() {
    let _engine = EmbeddedEngine::start().await;
}

async fn non_excepted_violation_fn() {
    let _engine = EmbeddedEngine::start().await;
}
"#;

    let entries = [NoMigrateEntry::Function {
        binary: "pretend_binary",
        function: "excepted_reinit_fn",
    }];

    let violations = run_lint(FIXTURE);
    assert_eq!(
        violations.len(),
        2,
        "sanity check: run_lint itself is exception-agnostic and must see \
        BOTH raw violations before any filtering is applied; got {violations:?}"
    );

    let remaining: Vec<&LintViolation> = violations
        .iter()
        .filter(|v| !is_excepted(&entries, "pretend_binary", v))
        .collect();

    assert_eq!(
        remaining.len(),
        1,
        "a function-granular exception must except ONLY the named function \
        (excepted_reinit_fn) — the other violation in the SAME binary \
        (non_excepted_violation_fn) must still be flagged, not blinded away; \
        got {remaining:?}"
    );
    assert_eq!(
        remaining[0].context, "non_excepted_violation_fn",
        "the surviving violation must be the non-excepted one, not the excepted one"
    );

    // Cross-check: a WholeBinary entry for the same binary WOULD swallow
    // both — proving the two variants really do behave differently, not
    // just carry different field names.
    let whole_binary_entries = [NoMigrateEntry::WholeBinary {
        binary: "pretend_binary",
    }];
    let remaining_whole_binary: Vec<&LintViolation> = violations
        .iter()
        .filter(|v| !is_excepted(&whole_binary_entries, "pretend_binary", v))
        .collect();
    assert!(
        remaining_whole_binary.is_empty(),
        "sanity check: a WholeBinary entry for the same binary must except \
        BOTH functions (this is the exact blind-spot the amendment moves \
        away from for coordination_schema); got {remaining_whole_binary:?}"
    );
}

// ---------------------------------------------------------------------------
// R-0032 as amended (#4119, #4165): connection constructors, environment reads
// and process spawns
// ---------------------------------------------------------------------------

/// The symbols found in `source`, without their contexts.
fn symbols(source: &str) -> Vec<String> {
    hits(source).into_iter().map(|(symbol, _)| symbol).collect()
}

/// Class (a): the four option types construct or configure a connection, so
/// every use of them in code is a violation, in whatever position.
#[test]
fn class_a_option_types_are_violations_in_every_position() {
    let positions: [fn(&str) -> String; 6] = [
        |t| format!("fn f() {{ {t}::new(); }}"),
        |t| format!("fn f(o: {t}) {{}}"),
        |t| format!("fn f() {{ let _ = \"u\".parse::<{t}>(); }}"),
        |t| format!("fn f() {{ <sqlx::postgres::{t}>::from_url(u); }}"),
        |t| format!("macro_rules! m {{ () => {{ {t}::default() }}; }}"),
        |t| format!("struct S {{ o: Option<{t}> }}"),
    ];
    for name in [
        "PgPoolOptions",
        "PoolOptions",
        "PgConnectOptions",
        "ConnectOptions",
    ] {
        for position in positions {
            let source = position(name);
            assert_eq!(symbols(&source), [format!("(a) {name}")], "{source}");
        }
    }
}

/// Class (a): the pool and connection types are violations only where the same
/// expression path continues with a connecting call.
#[test]
fn class_a_pool_and_connection_types_are_violations_on_a_connect_path() {
    for head in ["PgPool", "Pool", "PgConnection", "Connection"] {
        for call in [
            "connect",
            "connect_with",
            "connect_lazy",
            "connect_lazy_with",
        ] {
            for path in [
                format!("{head}::{call}(x)"),
                format!("sqlx::{head}::{call}(x)"),
                format!("{head}::<sqlx::Postgres>::{call}(x)"),
                format!("<{head}>::{call}(x)"),
                format!("{head}::options().max_connections(1).{call}(x)"),
            ] {
                let source = format!("fn f() {{ let _ = {path}; }}");
                assert_eq!(
                    symbols(&source),
                    [format!("(a) {head}::{call}")],
                    "{source}"
                );
            }
        }
    }
    assert_eq!(
        symbols("fn f() { <PgConnection as Connection>::connect(u); }"),
        ["(a) PgConnection::connect", "(a) Connection::connect"]
    );
}

/// A type position, a method on a value and a non-connecting path are not
/// connection constructors.
#[test]
fn class_a_type_positions_and_other_calls_are_not_violations() {
    for source in [
        "fn f(p: &sqlx::PgPool) -> PgPool { p.clone() }",
        "fn f(c: &mut PgConnection) { g(c) }",
        "fn f(p: Vec<PgPool>) { p.connect(); }",
        "fn f() { target.connect(x); connect(y); }",
        "fn f() { PgPool::clone(&p); }",
    ] {
        assert_eq!(symbols(source), Vec::<String>::new(), "{source}");
    }
}

/// `use` declarations are items, not executable code (R-0032 as amended).
#[test]
fn class_a_and_c_skip_use_declarations_but_not_the_code_after_them() {
    let source = "use sqlx::postgres::{PgPoolOptions, PgConnectOptions}; \
                  use std::env::{var, vars}; \
                  fn f() { use sqlx::ConnectOptions; PgPoolOptions::new(); }";
    assert_eq!(symbols(source), ["(a) PgPoolOptions"]);
}

/// Class (c): `vars` and `vars_os` expose every variable.
#[test]
fn class_c_reading_every_variable_is_a_violation() {
    for call in [
        "std::env::vars()",
        "env::vars()",
        "vars()",
        "std::env::vars_os()",
        "vars_os()",
    ] {
        let source = format!("fn f() {{ let _ = {call}; }}");
        let name = if call.contains("_os") {
            "vars_os"
        } else {
            "vars"
        };
        assert_eq!(symbols(&source), [format!("(c) {name}")], "{source}");
    }
}

/// Class (c): a read is admitted only with a literal name outside the database
/// and test prefixes. Every reading form is held to both halves.
#[test]
fn class_c_reads_admit_only_a_literal_outside_the_guarded_prefixes() {
    type Render = fn(&str) -> String;
    let forms: [(&str, Render); 5] = [
        ("var", |a| format!("std::env::var({a})")),
        ("var", |a| format!("var({a})")),
        ("var_os", |a| format!("env::var_os({a})")),
        ("env!", |a| format!("env!({a})")),
        ("option_env!", |a| format!("option_env!({a})")),
    ];
    for (form, render) in forms {
        for name in [
            "HOME",
            "CARGO_MANIFEST_DIR",
            "MNEMRA_HEALTH_PORT",
            "X_MNEMRA_TEST_A",
        ] {
            let source = format!("fn f() {{ let _ = {}; }}", render(&format!("\"{name}\"")));
            assert_eq!(symbols(&source), Vec::<String>::new(), "{source}");
        }
        for name in [
            "MNEMRA_DATABASE_URL",
            "MNEMRA_DATABASE_PASSWORD_FILE",
            "MNEMRA_TEST_DATABASE_URL",
            "MNEMRA_TEST_RUN_ID",
            "MNEMRA_TEST_SUPERUSER_PASSWORD_FILE",
        ] {
            let source = format!("fn f() {{ let _ = {}; }}", render(&format!("\"{name}\"")));
            assert_eq!(symbols(&source), [format!("(c) {form} {name}")], "{source}");
        }
        for argument in [
            "URL_CONST",
            "concat!(\"MNEMRA_\", \"TEST_X\")",
            "key",
            "&name",
        ] {
            let source = format!("fn f() {{ let _ = {}; }}", render(argument));
            assert_eq!(
                symbols(&source),
                [format!("(c) {form} non-literal")],
                "{source}"
            );
        }
    }
    // A reading function passed as a value takes whatever it is handed.
    assert_eq!(
        symbols("fn f() { names.map(std::env::var); }"),
        ["(c) var non-literal"]
    );
}

/// Comments, doc attributes and string literals naming a guarded variable or
/// constructor leave the result unchanged.
#[test]
fn class_a_and_c_ignore_comments_doc_attributes_and_literals() {
    let source = "//! std::env::var(\"MNEMRA_TEST_DATABASE_URL\")\n\
                  /// PgPoolOptions::new() reads MNEMRA_TEST_DATABASE_URL\n\
                  // std::env::vars()\n\
                  fn f() { let _ = \"PgPool::connect(std::env::vars())\"; }";
    assert_eq!(symbols(source), Vec::<String>::new());
}

/// Every `Command::new` is found, whatever it spawns.
#[test]
fn process_spawn_sites_are_found() {
    assert_eq!(
        symbols("fn f() { std::process::Command::new(\"cp\"); <Command>::new(x); }"),
        ["Command::new", "Command::new"]
    );
}

// ---------------------------------------------------------------------------
// Exception lists: what each one admits, and what it does not
// ---------------------------------------------------------------------------

/// Run the sentinel admission over `source` as `file`, with one entry per
/// `(function, literal)`, returning the refused symbols and the list problems.
fn judge_sentinels(source: &str, entry: Sentinel) -> (Vec<String>, Vec<String>) {
    let entries = [entry];
    let mut sites = [0];
    let refused = run_lint(source)
        .into_iter()
        .filter(|v| !admit_by_sentinel(&entries, &mut sites, "t.rs", v))
        .map(|v| v.symbol)
        .collect();
    (refused, sentinel_problems(&entries, 1, &sites))
}

const LOOPBACK: &str = "postgres://u@127.0.0.1:1/x";

fn sentinel_entry(literal: &'static str) -> Sentinel {
    Sentinel {
        file: "t.rs",
        function: "f",
        literal,
    }
}

#[test]
fn a_sentinel_admits_one_lazy_chain() {
    let source = format!(
        "fn f() {{ PgPoolOptions::new().max_lifetime(None).connect_lazy(\"{LOOPBACK}\")\
         .expect(\"lazy\"); }}"
    );
    let (refused, problems) = judge_sentinels(&source, sentinel_entry(LOOPBACK));
    assert_eq!(refused, Vec::<String>::new());
    assert_eq!(problems, Vec::<String>::new());
}

/// A second constructor is a second site, wherever it sits: beside the admitted
/// chain, or nested in one of its arguments.
#[test]
fn a_sentinel_does_not_admit_a_second_constructor() {
    let beside = format!(
        "fn f() {{ PgPool::connect_lazy(\"{LOOPBACK}\"); PgPool::connect_lazy(\"{LOOPBACK}\"); }}"
    );
    let nested = format!(
        "fn f() {{ PgPoolOptions::new().after_connect(PgPool::connect(u))\
         .connect_lazy(\"{LOOPBACK}\"); }}"
    );
    for (source, expected) in [
        (beside, "(a) PgPool::connect_lazy"),
        (nested, "(a) PgPool::connect"),
    ] {
        let (refused, _) = judge_sentinels(&source, sentinel_entry(LOOPBACK));
        assert_eq!(refused, [expected], "{source}");
    }
}

/// The five V0 R-0120-f(ii) seeds: site and recorded literal agree, and the
/// literal can reach something other than loopback port 1.
#[test]
fn a_sentinel_literal_that_could_reach_a_server_is_refused() {
    for literal in [
        "postgres://u@127.0.0.1:15432/x",
        "postgres://u@127.0.0.1:1/x?port=1",
        "postgres://u@127.0.0.1:1/x?host=/tmp",
        "postgres://u@127.0.0.1:1,db.example:5432/x",
        "postgres://u@localhost:5432/realdb",
    ] {
        let source = format!("fn f() {{ PgPool::connect_lazy(\"{literal}\"); }}");
        let (refused, problems) = judge_sentinels(&source, sentinel_entry(literal));
        assert_eq!(refused, ["(a) PgPool::connect_lazy"], "{literal}");
        assert!(
            problems
                .iter()
                .any(|p| p.starts_with("[t.rs]") && p.contains("parser refuses")),
            "{literal}: {problems:?}"
        );
    }
}

#[test]
fn a_sentinel_admits_only_a_literal_handed_to_connect_lazy() {
    for (source, expected) in [
        (
            format!("fn f() {{ PgPool::connect(\"{LOOPBACK}\"); }}"),
            "(a) PgPool::connect",
        ),
        (
            "fn f() { PgPool::connect_lazy(URL); }".to_string(),
            "(a) PgPool::connect_lazy",
        ),
        (
            "fn f() { PgPool::connect_lazy(\"postgres://u@127.0.0.1:1/y\"); }".to_string(),
            "(a) PgPool::connect_lazy",
        ),
        (
            format!("fn g() {{ PgPool::connect_lazy(\"{LOOPBACK}\"); }}"),
            "(a) PgPool::connect_lazy",
        ),
    ] {
        let (refused, problems) = judge_sentinels(&source, sentinel_entry(LOOPBACK));
        assert_eq!(refused, [expected], "{source}");
        assert!(
            problems.iter().any(|p| p.contains("stale")),
            "{source}: {problems:?}"
        );
    }
}

#[test]
fn a_fourth_sentinel_without_the_pin_bump_is_refused() {
    let entries = [(); 4].map(|()| sentinel_entry(LOOPBACK));
    let problems = sentinel_problems(&entries, SENTINEL_COUNT, &[1; 4]);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        problems[0].contains("4 entries, pinned at 3"),
        "{problems:?}"
    );
    assert!(problems[0].contains("t.rs"), "{problems:?}");
}

/// The engine-symbol register excepts no constructor and no environment read,
/// even as a whole-binary entry.
#[test]
fn the_no_migrate_register_is_consulted_for_engine_symbols_only() {
    let whole = [NoMigrateEntry::WholeBinary { binary: "b" }];
    for source in [
        "fn f() { PgPoolOptions::new(); }",
        "fn f() { PgPool::connect(u); }",
        "fn f() { std::env::var(\"MNEMRA_TEST_DATABASE_URL\"); }",
        "fn f() { std::env::vars(); }",
    ] {
        let found = run_lint(source);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        assert!(!is_excepted(&whole, "b", &found[0]), "{source}");
    }
    let engine = run_lint("fn f() { EmbeddedEngine::start(); }");
    assert!(
        is_excepted(&whole, "b", &engine[0]),
        "control: it does except an engine symbol"
    );
}

#[test]
fn the_fixture_module_is_exempt_from_construction_rules_and_not_from_spawns() {
    let found = run_lint("fn f() { PgPoolOptions::new(); Command::new(\"x\"); }");
    let exempt = |file: &str| {
        found
            .iter()
            .map(|v| (v.symbol.as_str(), fixture_exempts(file, v)))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        exempt(FIXTURE_MODULE_RELATIVE_PATH),
        [("(a) PgPoolOptions", true), (SYM_SPAWN, false)]
    );
    assert_eq!(
        exempt("common/other.rs"),
        [("(a) PgPoolOptions", false), (SYM_SPAWN, false)]
    );
}

// --- spawns ---------------------------------------------------------------

const TEST_SPAWN: SpawnEntry = SpawnEntry {
    file: "t.rs",
    function: "f",
    program: "bin",
    spawns: Spawns::Production {
        variables: &["MNEMRA_TOKEN_FILE"],
        inherits_environment: false,
    },
};

fn judge_spawns(source: &str) -> Vec<String> {
    let hits: Vec<(String, LintViolation)> = run_lint(source)
        .into_iter()
        .filter(|v| is_spawn_symbol(&v.symbol))
        .map(|v| ("t.rs".to_string(), v))
        .collect();
    spawn_problems(&hits, &[TEST_SPAWN], 1, 0)
}

const CLEARED_SPAWN: &str =
    "fn f() { Command::new(bin).env_clear().env(\"MNEMRA_TOKEN_FILE\", p).spawn(); }";

/// Each seed differs from a passing source by the one thing it names.
#[test]
fn the_spawn_allowlist_refuses_each_departure_from_an_entry() {
    assert_eq!(judge_spawns(CLEARED_SPAWN), Vec::<String>::new());
    let seeded = |from: &str, to: &str| {
        assert!(CLEARED_SPAWN.contains(from), "seed anchor {from}");
        CLEARED_SPAWN.replace(from, to)
    };
    for (source, expected) in [
        (seeded(".env_clear()", ""), "without env_clear()"),
        (
            seeded("Command::new(bin)", "Command::new(other)"),
            "unlisted",
        ),
        (seeded("fn f()", "fn g()"), "unlisted"),
        (
            seeded(".spawn();", ".spawn(); Command::new(bin).env_clear();"),
            "unlisted",
        ),
        (
            seeded(".spawn()", ".env(\"MNEMRA_TEST_DATABASE_URL\", u).spawn()"),
            ".env(\"MNEMRA_TEST_DATABASE_URL\") in f is not in",
        ),
        (
            seeded(".spawn()", ".env(NAME, u).spawn()"),
            "non-literal name",
        ),
        (seeded(".spawn()", ".envs(all).spawn()"), ".envs( call"),
        (
            seeded(
                ".spawn();",
                ".spawn(); } fn helper(c: &mut Cmd) { c.env(\"MNEMRA_TOKEN_FILE\", p);",
            ),
            "in helper is not in",
        ),
        (
            seeded(".env(\"MNEMRA_TOKEN_FILE\", p)", ""),
            "no .env( call passes: stale",
        ),
        ("fn f() {}".to_string(), "has no site: stale"),
    ] {
        let problems = judge_spawns(&source);
        assert!(
            problems.iter().any(|p| p.contains(expected)),
            "{source}: {problems:?}"
        );
    }
}

#[test]
fn the_interim_environment_exception_is_pinned_and_goes_stale() {
    let inherits = |file| SpawnEntry {
        file,
        spawns: Spawns::Production {
            variables: &[],
            inherits_environment: true,
        },
        ..TEST_SPAWN
    };
    let hits = |file: &str, source: &str| -> Vec<(String, LintViolation)> {
        run_lint(source)
            .into_iter()
            .map(|v| (file.to_string(), v))
            .collect()
    };
    let bare = "fn f() { Command::new(bin).spawn(); }";
    let smoke = hits("smoke_e2e.rs", bare);
    assert_eq!(
        spawn_problems(&smoke, &[inherits("smoke_e2e.rs")], 1, 1),
        Vec::<String>::new()
    );
    let cleared = hits("smoke_e2e.rs", "fn f() { Command::new(bin).env_clear(); }");
    for (problems, expected) in [
        (
            spawn_problems(&smoke, &[inherits("smoke_e2e.rs")], 1, 0),
            "pinned at 0",
        ),
        (
            spawn_problems(&hits("t.rs", bare), &[inherits("t.rs")], 1, 1),
            "only smoke_e2e.rs",
        ),
        (
            spawn_problems(&cleared, &[inherits("smoke_e2e.rs")], 1, 1),
            "remove its interim exception",
        ),
        (
            spawn_problems(&smoke, &[inherits("smoke_e2e.rs")], 2, 1),
            "pinned at 2",
        ),
    ] {
        assert!(
            problems.iter().any(|p| p.contains(expected)),
            "{expected}: {problems:?}"
        );
    }
}

/// An `Other` entry cannot stand in for the host.
#[test]
fn an_other_entry_must_show_its_program_is_not_the_host() {
    let problems = |program: &'static str| {
        let entry = other("t.rs", "f", program);
        let hits: Vec<(String, LintViolation)> =
            run_lint(&format!("fn f() {{ Command::new({program}).spawn(); }}"))
                .into_iter()
                .map(|v| ("t.rs".to_string(), v))
                .collect();
        spawn_problems(&hits, &[entry], 1, 0)
    };
    for program in ["\"bash\"", RUNNING_TEST_BINARY] {
        assert_eq!(problems(program), Vec::<String>::new(), "{program}");
    }
    for program in [
        "&binary_path",
        "exe",
        "\"mnemra\"",
        "\"target/debug/mnemra\"",
        "env!(\"CARGO_BIN_EXE_mnemra\")",
    ] {
        let found = problems(program);
        assert_eq!(found.len(), 1, "{program}: {found:?}");
        assert!(found[0].contains("`Production`"), "{program}: {found:?}");
    }
}

#[test]
fn a_production_entry_cannot_pass_a_test_variable_to_the_host() {
    let problems = |variables: &'static [&'static str], name: &str| {
        let entry = SpawnEntry {
            spawns: Spawns::Production {
                variables,
                inherits_environment: false,
            },
            ..TEST_SPAWN
        };
        let hits: Vec<(String, LintViolation)> = run_lint(&format!(
            "fn f() {{ Command::new(bin).env_clear().env(\"{name}\", p); }}"
        ))
        .into_iter()
        .map(|v| ("t.rs".to_string(), v))
        .collect();
        spawn_problems(&hits, &[entry], 1, 0)
    };
    assert_eq!(
        problems(&["MNEMRA_DATABASE_URL"], "MNEMRA_DATABASE_URL"),
        Vec::<String>::new()
    );
    let found = problems(&["MNEMRA_TEST_RUN_ID"], "MNEMRA_TEST_RUN_ID");
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("lists MNEMRA_TEST_RUN_ID"), "{found:?}");
}

// --- test-gated code outside tests/ ----------------------------------------

fn sources(files: &[(&str, &str)]) -> BTreeMap<PathBuf, String> {
    files
        .iter()
        .map(|(path, text)| (PathBuf::from(path), text.to_string()))
        .collect()
}

fn gated_violations(files: &[(&str, &str)]) -> Vec<String> {
    test_code_violations(&test_code(&sources(files)).expect("fixture sources are readable"))
}

/// Whatever compiles only under test is scanned, in whatever position.
#[test]
fn a_constructor_in_test_gated_code_is_caught() {
    const BAD: &str = "PgPoolOptions::new()";
    for source in [
        format!("#[cfg(test)] fn f() {{ {BAD}; }}"),
        format!("#[cfg(test)] mod t {{ fn f() {{ {BAD}; }} }}"),
        format!("#[cfg(all(test, unix))] pub(crate) async fn f() {{ {BAD}; }}"),
        format!("#[cfg(test)] fn f() -> [u8; 2] {{ {BAD}; }}"),
        format!("#[test] fn f() {{ {BAD}; }}"),
        format!("#[tokio::test(flavor = \"multi_thread\")] async fn f() {{ {BAD}; }}"),
        format!("struct S; impl S {{ #[cfg(test)] fn f() {{ {BAD}; }} }}"),
        format!("#[cfg(test)] impl Foo<{{ N }}> for S {{ fn f() {{ {BAD}; }} }}"),
        format!("fn f() {{ #[cfg(test)] let x = S {{ a }}.and({BAD}); }}"),
        format!("fn f() {{ #![cfg(test)] {BAD}; }}"),
        format!("#[cfg(test)] const C: () = {{ {BAD}; }};"),
    ] {
        assert_eq!(
            gated_violations(&[("a.rs", &source)]),
            ["[a.rs] (a) PgPoolOptions"],
            "{source}"
        );
    }
}

#[test]
fn production_code_is_out_of_scope() {
    let source = "#[cfg(test)] mod t {} fn f() { PgPoolOptions::new(); } \
                  #[cfg(feature = \"test-hooks\")] fn g() { PgPoolOptions::new(); }";
    assert_eq!(gated_violations(&[("a.rs", source)]), Vec::<String>::new());
}

/// A test module in its own file is scanned whole, and so are its children.
#[test]
fn a_test_module_in_another_file_is_scanned() {
    const BAD: &str = "fn f() { PgPoolOptions::new(); }";
    for (root, decl, child) in [
        ("a.rs", "#[cfg(test)] mod t;", "a/t.rs"),
        ("a.rs", "#[cfg(test)] pub(crate) mod t;", "a/t/mod.rs"),
        ("a/mod.rs", "#[cfg(test)] mod t;", "a/t.rs"),
        ("mnemra_host.rs", "#[cfg(test)] mod t;", "t.rs"),
    ] {
        assert_eq!(
            gated_violations(&[(root, decl), (child, BAD)]),
            [format!("[{child}] (a) PgPoolOptions")],
            "{root}: {decl}"
        );
    }
    assert_eq!(
        gated_violations(&[
            ("a.rs", "#[cfg(test)] mod t;"),
            ("a/t.rs", "mod u;"),
            ("a/t/u.rs", BAD),
        ]),
        ["[a/t/u.rs] (a) PgPoolOptions"]
    );
}

#[test]
fn test_gated_code_that_cannot_be_read_fails_closed() {
    let missing = test_code(&sources(&[("a.rs", "#[cfg(test)] mod t;")]));
    assert!(missing.is_err_and(|e| e.contains("a.rs") && e.contains("`t`")));
    // The target exists, so the refusal is of the form and not a missing file.
    for (decl, target) in [
        ("#[cfg(test)] mod m { mod t; }", "a/m/t.rs"),
        ("#[cfg(test)] #[path = \"x/y.rs\"] mod t;", "x/y.rs"),
    ] {
        let refused = test_code(&sources(&[("a.rs", decl), (target, "")]));
        assert!(
            refused.is_err_and(|e| e.contains("a.rs") && e.contains("cannot follow")),
            "{decl}"
        );
    }
    let unparseable = test_code(&sources(&[("a.rs", "fn broken( {")]));
    assert!(unparseable.is_err_and(|e| e.contains("a.rs")));
}
