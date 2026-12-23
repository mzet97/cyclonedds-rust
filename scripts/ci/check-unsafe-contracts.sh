#!/usr/bin/env bash
# Unsafe inventory and SAFETY policy gate.
#
# For every tracked .rs file the gate records what SAFETY.md is about:
#
#   operations    `unsafe` keywords outside comments and string literals
#   undocumented  of those, how many have no `safety` comment nearby
#   uncaught      `extern "C"` function definitions whose body never mentions
#                 `catch_unwind`
#   ffi           functions declared in `extern "C"` blocks: the native surface
#   digest        hash of the code of every line with an `unsafe` keyword
#
# Comments are not counted, so writing the `// SAFETY:` contract SAFETY.md asks
# for does not move the inventory, and the digest makes a change to unsafe code
# a drift even when it keeps every count. `operations`, `ffi` and the digest
# have to match the baseline exactly; `undocumented` and `uncaught` are
# ceilings that may come down but not go up. A checkout with CRLF line endings
# counts the same as one with LF.
#
#   scripts/ci/check-unsafe-contracts.sh             check (what CI runs)
#   scripts/ci/check-unsafe-contracts.sh --update    rewrite the baseline
#   scripts/ci/check-unsafe-contracts.sh --self-test run the gate on fixtures
#
# --update is one command on purpose. What stands between a change to unsafe
# code and main is not the effort of editing a file: it is the baseline diff
# showing up in the change, for a reviewer to read.
#
# The gate sees tracked files (`git ls-files`), as it always did.
set -euo pipefail
# Byte-order matching and sorting: dictionary-order locales disagree on punctuation.
export LC_ALL=C

usage() {
  sed -n '2,/^set -euo/p' "$0" | sed '$d' | sed 's/^# \{0,1\}//'
}

self_path="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/$(basename "${BASH_SOURCE[0]}")"
mode="${1:-}"
case "$mode" in
  '' | --update | --self-test) ;;
  -h | --help | help)
    usage
    exit 0
    ;;
  *)
    printf 'unknown argument: %s\n\n' "$mode" >&2
    usage >&2
    exit 2
    ;;
esac
if [ "$#" -gt 1 ]; then
  printf 'one argument at most\n\n' >&2
  usage >&2
  exit 2
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# ── the scan ─────────────────────────────────────────────────────────────────

# The inventory of one tree of Rust sources, read a file at a time.
#
# `lex` turns a line into the code that remains once comments (collected in
# `cmt`) and string literals are taken out. Only string literals that are ABI
# names stay, so that `extern "C"` can be recognised. Block comments and raw
# strings continue across lines; an ordinary string ends with its line.
#
# What is left is counted, not parsed: a comment that mentions `unsafe` is not
# an operation, and a string that quotes code is skipped.
cat > "$work/inventory.awk" <<'AWK'
function reset_lexer() {
  in_block = 0
  raw_hashes = -1
}

function lex(line,    i, n, c, d, k, start, text, end) {
  n = length(line)
  i = 1
  while (i <= n) {
    c = substr(line, i, 1)
    if (in_block) {
      if (c == "/" && substr(line, i + 1, 1) == "*") {
        in_block++
        cmt = cmt "/*"
        i += 2
        continue
      }
      if (c == "*" && substr(line, i + 1, 1) == "/") {
        in_block--
        cmt = cmt "*/"
        i += 2
        continue
      }
      cmt = cmt c
      i++
      continue
    }
    if (raw_hashes >= 0) {
      if (c == "\"") {
        k = 0
        while (substr(line, i + 1 + k, 1) == "#") k++
        if (k >= raw_hashes) {
          end = i + 1 + raw_hashes
          raw_hashes = -1
          i = end
          continue
        }
      }
      i++
      continue
    }
    if (c == "/" && substr(line, i + 1, 1) == "/") {
      cmt = cmt substr(line, i)
      break
    }
    if (c == "/" && substr(line, i + 1, 1) == "*") {
      in_block = 1
      cmt = cmt "/*"
      i += 2
      continue
    }
    if (c == "\"") {
      start = i
      for (i++; i <= n; i++) {
        d = substr(line, i, 1)
        if (d == "\\") {
          i++
          continue
        }
        if (d == "\"") break
      }
      text = substr(line, start, i - start + 1)
      code = code (text == "\"C\"" || text == "\"system\"" ? text : "S")
      i++
      continue
    }
    if (c == "r") {
      for (k = 0; substr(line, i + 1 + k, 1) == "#"; k++) ;
      if (substr(line, i + 1 + k, 1) == "\"") {
        raw_hashes = k
        code = code "S"
        i += 2 + k
        continue
      }
    }
    if (c == "'") {
      d = substr(line, i + 1, 1)
      if (d == "\\") {
        i += 2
        d = substr(line, i, 1)
        if (d == "x") {
          i += 2
        } else if (d == "u") {
          while (i <= n && substr(line, i, 1) != "}") i++
          i++
        } else {
          i++
        }
        i++
        code = code "C"
        continue
      }
      if (substr(line, i + 2, 1) == "'") {
        code = code "C"
        i += 3
        continue
      }
    }
    code = code c
    i++
  }
}

# How many times `word` appears in `s` as a whole word.
function count_word(s, word,    i, rest, len, found) {
  rest = " " s " "
  gsub(/[^A-Za-z0-9_]/, " ", rest)
  len = length(word)
  found = 0
  while ((i = index(rest, word)) > 0) {
    if (substr(rest, i - 1, 1) == " " && substr(rest, i + len, 1) == " ") found++
    rest = substr(rest, i + len)
  }
  return found
}

function trim(s) {
  sub(/^ +/, "", s)
  sub(/ +$/, "", s)
  return s
}

# Is the operation on line `i` covered by a contract? One is a comment that
# says `safety`: on the line itself; above it, among the comments and
# attributes that lead up to it (a blank line ends them, and two one-line
# `unsafe impl` share the contract written above the first); or below it, as
# the comment that opens the block.
function has_contract(i,    j, t, r) {
  if (tolower(cmts[i]) ~ /safety/) return 1
  for (j = i - 1; j >= 1; j--) {
    t = trim(codes[j])
    if (t == "") {
      r = trim(raw[j])
      if (r == "") break
    } else if (substr(t, 1, 1) != "#" && t !~ /^unsafe impl .* \{\}$/) {
      break
    }
    if (tolower(cmts[j]) ~ /safety/) return 1
  }
  for (j = i + 1; j <= n && j <= i + 8; j++) {
    if (tolower(cmts[j]) ~ /safety/) return 1
    if (trim(codes[j]) != "") return 0
  }
  return 0
}

# Two rolling hashes below 2^26, printed as 14 hex digits. Awk arithmetic is
# exact this far on every implementation, so the digest is the same everywhere.
function digest_of(text,    i, n, h1, h2, c) {
  h1 = 7
  h2 = 11
  n = length(text)
  for (i = 1; i <= n; i++) {
    c = ord[substr(text, i, 1)] + 0
    h1 = (h1 * 131 + c) % 67108859
    h2 = (h2 * 137 + c) % 67108861
  }
  return sprintf("%07x%07x", h1, h2)
}

function finish(    i, c, copy, before, depth, opens, closes, k, lines,
                  ops, undoc, uncaught, ffi, ext, sig, sig_depth, sig_lines,
                  in_body, body) {
  if (n == 0) return
  ops = 0
  undoc = 0
  uncaught = 0
  ffi = 0
  depth = 0
  ext = 0
  sig = 0
  sig_lines = 0
  in_body = 0
  body = ""
  lines = ""
  for (i = 1; i <= n; i++) {
    c = codes[i]
    before = depth
    copy = c
    opens = gsub(/\{/, "", copy)
    closes = gsub(/\}/, "", copy)
    depth = before + opens - closes

    # Declarations inside an `extern "C" { ... }` block.
    if (ext > 0) {
      ffi += count_word(c, "fn")
      if (depth < ext) ext = 0
    } else if (c ~ /(^|[^A-Za-z0-9_])extern +"(C|system)" *\{/) {
      ext = depth
    }

    # An `extern "C" fn` with a name and a body: a definition, the name maybe
    # one a macro fills in. Its signature may run over several lines before
    # the body opens.
    if (!sig && ext == 0 && c ~ /(^|[^A-Za-z0-9_])(unsafe +)?extern +"(C|system)"( +unsafe)? +fn +[$A-Za-z_]/) {
      sig = 1
      sig_depth = before
      sig_lines = 0
      body = ""
    }
    if (sig) {
      if (opens > 0) in_body = 1
      if (in_body) body = body c "\n"
      if (in_body && depth == sig_depth) {
        if (body !~ /catch_unwind/) uncaught++
        sig = 0
        in_body = 0
      } else if (++sig_lines > 12) {
        sig = 0
      }
    }

    k = count_word(c, "unsafe")
    if (k > 0) {
      ops += k
      lines = lines trim(c) "\n"
      if (!has_contract(i)) undoc += k
    }
  }
  if (ops + ffi + uncaught == 0) return
  printf "%d %d %d %d %s %s\n", ops, undoc, uncaught, ffi, digest_of(lines), path
}

BEGIN {
  tab = sprintf("%c", 9)
  for (i = 1; i <= 255; i++) ord[sprintf("%c", i)] = i
}

FNR == 1 {
  finish()
  reset_lexer()
  path = FILENAME
  n = 0
  split("", raw)
  split("", codes)
  split("", cmts)
}

{
  line = $0
  sub(/\r$/, "", line)
  cmt = ""
  code = ""
  lex(line)
  gsub(tab, " ", code)
  n++
  raw[n] = line
  codes[n] = code
  cmts[n] = cmt
}

END {
  finish()
}
AWK

# One record per file with anything to inventory, sorted by path:
#   operations undocumented uncaught ffi digest path
inventory() (
  cd "$(git rev-parse --show-toplevel)"
  git ls-files -z -- '*.rs' | xargs -0 -n 40 awk -f "$work/inventory.awk" | sort
)

# ── compare ──────────────────────────────────────────────────────────────────

update_baseline() {
  {
    cat <<'HEADER'
# Baseline of scripts/ci/check-unsafe-contracts.sh. To change it, run
#   scripts/ci/check-unsafe-contracts.sh --update
# and read the diff of this file: it lists every change to unsafe code.
#
# operations undocumented uncaught ffi digest path
HEADER
    cat "$work/inventory.txt"
  } > "$baseline"
  printf 'unsafe inventory rewritten (%s files): review the diff of %s\n' \
    "$(wc -l < "$work/inventory.txt" | tr -d ' ')" "${baseline#"$root"/}"
}

check_baseline() {
  local status=0
  # `tr` first: a checkout that converts line endings still finds its baseline.
  awk '
    NR == FNR {
      if ($0 !~ /^#/ && NF == 6) base[$6] = $0
      next
    }
    !($6 in base) {
      printf "  %s: not in the inventory (operations %s, undocumented %s, uncaught %s, ffi %s)\n", $6, $1, $2, $3, $4
      bad = 1
      next
    }
    {
      seen[$6] = 1
      split(base[$6], old, " ")
      if ($1 != old[1]) {
        printf "  %s: unsafe operations %s -> %s\n", $6, old[1], $1
        bad = 1
      }
      if ($4 != old[4]) {
        printf "  %s: functions declared in extern blocks %s -> %s\n", $6, old[4], $4
        bad = 1
      }
      if ($1 == old[1] && $5 != old[5]) {
        printf "  %s: unsafe code changed with the same counts\n", $6
        bad = 1
      }
      if ($2 > old[2]) {
        printf "  %s: undocumented unsafe operations %s -> %s\n", $6, old[2], $2
        bad = 1
      }
      if ($3 > old[3]) {
        printf "  %s: extern \"C\" functions whose body lacks catch_unwind %s -> %s\n", $6, old[3], $3
        bad = 1
      }
    }
    END {
      for (p in base) {
        if (!(p in seen)) {
          printf "  %s: in the inventory, with nothing left to inventory\n", p
          bad = 1
        }
      }
      exit bad
    }
  ' <(tr -d '\r' < "$baseline") "$work/inventory.txt" || status=$?
  if [ "$status" -ne 0 ]; then
    printf '%s\n' 'unsafe inventory drift; review every new or changed unsafe operation, add the SAFETY contract, then run scripts/ci/check-unsafe-contracts.sh --update and commit the result' >&2
    return "$status"
  fi
  printf 'unsafe inventory check: PASS (%s files)\n' "$(wc -l < "$work/inventory.txt" | tr -d ' ')"
}

root="$(git rev-parse --show-toplevel)"
baseline="$root/scripts/ci/unsafe-inventory.txt"

if [ "$mode" != "--self-test" ]; then
  inventory > "$work/inventory.txt"
  if [ "$mode" = "--update" ]; then
    update_baseline
    exit 0
  fi
  if [ ! -f "$baseline" ]; then
    printf 'no unsafe inventory at %s; run scripts/ci/check-unsafe-contracts.sh --update\n' \
      "${baseline#"$root"/}" >&2
    exit 1
  fi
  check_baseline
  exit 0
fi

# ── self-test ────────────────────────────────────────────────────────────────

# A throwaway repository whose fixtures stand still for the cases the gate
# exists for. Every step runs this very script, in check mode, inside it.
fixture="$(mktemp -d)"
trap 'rm -rf "$work" "$fixture"' EXIT
failures=0

write_a() {
  cat > "$fixture/src/a.rs" <<'RUST'
// A contract that names what it protects is not an operation: this
// comment says unsafe three times, unsafe.
/// # Safety
/// `p` must be non-null: the dereference below relies on it.
pub unsafe fn f(p: *const u8) -> u8 {
    // SAFETY: the caller upholds the contract.
    unsafe { *p }
}

pub fn g(p: *const u8) -> u8 {
    let quoted = "unsafe { is only a string }";
    let raw = r#"unsafe impl Send for X {}"#;
    let quote = '"';
    let _ = (quoted, raw, quote);
    unsafe { std::ptr::read(p) } // SAFETY: same line, trailing comment
}

/* unsafe inside a block comment */

// SAFETY: written once, for both of the one-line impls below it.
unsafe impl Sync for Marker2 {}
unsafe impl Send for Marker2 {}

pub fn inside(p: *const u8) -> u8 {
    unsafe {
        // SAFETY: the comment that opens the block is a contract too.
        std::ptr::read(p)
    }
}

unsafe impl Send for Marker {}
RUST
}

write_b() {
  cat > "$fixture/src/b.rs" <<'RUST'
// SAFETY: each declaration is the header's, argument for argument.
unsafe extern "C" {
    pub fn dds_one(a: u32) -> i32;
    pub fn dds_two();
}

extern "C" fn plain(arg: *mut core::ffi::c_void) -> u32 {
    let _ = arg;
    0
}

/// # Safety
/// Only CycloneDDS calls it, with a live filter.
pub unsafe extern "C" fn caught(
    arg: *mut core::ffi::c_void,
) -> bool {
    let _ = arg;
    std::panic::catch_unwind(|| true).unwrap_or(false)
}

type Callback = Option<unsafe extern "C" fn(u32) -> u32>;
RUST
}

commit_fixtures() {
  git -C "$fixture" add -A
  git -C "$fixture" -c user.name=gate -c user.email=gate@example.invalid commit -qm fixtures
}

gate() {
  (cd "$fixture" && bash "$self_path" "$@")
}

expect_pass() {
  if gate > "$work/out" 2>&1; then
    printf '  ok    %s\n' "$1"
  else
    printf '  FAIL  %s\n' "$1"
    sed 's/^/        /' "$work/out"
    failures=$((failures + 1))
  fi
}

expect_fail() {
  if gate > "$work/out" 2>&1; then
    printf '  FAIL  %s (the gate passed)\n' "$1"
    failures=$((failures + 1))
  elif grep -qF -- "$2" "$work/out"; then
    printf '  ok    %s\n' "$1"
  else
    printf '  FAIL  %s (nothing said "%s")\n' "$1" "$2"
    sed 's/^/        /' "$work/out"
    failures=$((failures + 1))
  fi
}

expect_record() {
  if awk -v p="$1" -v want="$2" '$6 == p { ok = ($1 " " $2 " " $3 " " $4 == want) } END { exit !ok }' \
      <(tr -d '\r' < "$fixture/scripts/ci/unsafe-inventory.txt"); then
    printf '  ok    %s is inventoried as %s\n' "$1" "$2"
  else
    printf '  FAIL  %s is not inventoried as %s\n' "$1" "$2"
    failures=$((failures + 1))
  fi
}

# Replaces the one line that is exactly `$2` by `$3`, escape sequences in
# `$3` included.
substitute() {
  awk -v want="$2" -v rep="$3" '$0 == want { print rep; next } { print }' "$1" > "$1.new" \
    && mv "$1.new" "$1"
}

to_crlf() {
  for f in "$fixture"/src/*.rs "$fixture/scripts/ci/unsafe-inventory.txt"; do
    awk '{ printf "%s\r\n", $0 }' "$f" > "$f.crlf" && mv "$f.crlf" "$f"
  done
}

to_lf() {
  for f in "$fixture"/src/*.rs "$fixture/scripts/ci/unsafe-inventory.txt"; do
    tr -d '\r' < "$f" > "$f.lf" && mv "$f.lf" "$f"
  done
}

git init -q "$fixture"
# The CRLF step converts the working copy itself; git must not undo it.
git -C "$fixture" config core.autocrlf false
mkdir -p "$fixture/src" "$fixture/scripts/ci"
write_a
write_b
printf 'pub fn clean() {}\n' > "$fixture/src/clean.rs"
commit_fixtures

printf 'unsafe gate self-test\n'
expect_fail 'a repository without a baseline fails and says how to make one' \
  'no unsafe inventory at'
gate --update > "$work/out" 2>&1 \
  || { printf '  FAIL  --update exited %s\n' "$?"; failures=$((failures + 1)); }
expect_pass 'a fresh baseline passes'
expect_record src/a.rs '7 1 0 0'
expect_record src/b.rs '3 1 1 2'
if grep -q ' src/clean.rs$' <(tr -d '\r' < "$fixture/scripts/ci/unsafe-inventory.txt"); then
  printf '  FAIL  a file without unsafe code is in the inventory\n'
  failures=$((failures + 1))
else
  printf '  ok    a file without unsafe code is left out\n'
fi

to_crlf
expect_pass 'a CRLF checkout passes against the same baseline'
to_lf

substitute "$fixture/src/a.rs" 'unsafe impl Send for Marker {}' \
  '// SAFETY: Marker owns nothing, so unsafe impl Send is sound.\nunsafe impl Send for Marker {}'
expect_pass 'a SAFETY contract that names unsafe does not move the inventory'
commit_fixtures
gate --update > "$work/out" 2>&1
expect_record src/a.rs '7 0 0 0'

substitute "$fixture/src/a.rs" '    unsafe { *p }' '    unsafe { std::ptr::read_volatile(p) }'
expect_fail 'unsafe code changed with the same counts' 'src/a.rs: unsafe code changed'
commit_fixtures
gate --update > "$work/out" 2>&1

printf '\npub fn h(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n' >> "$fixture/src/a.rs"
expect_fail 'a new operation without a contract' 'src/a.rs: undocumented unsafe operations 0 -> 1'
printf '\n// SAFETY: CycloneDDS passes a pointer it keeps alive.\nunsafe { *p }\n' >> "$fixture/src/a.rs"
expect_fail 'a new operation with a contract is a drift until it is accepted' \
  'src/a.rs: unsafe operations 7 -> 9'
commit_fixtures
gate --update > "$work/out" 2>&1

printf '\nextern "C" fn again() {}\n' >> "$fixture/src/b.rs"
expect_fail 'an extern "C" function whose body has no catch_unwind' \
  'src/b.rs: extern "C" functions whose body lacks catch_unwind 1 -> 2'
substitute "$fixture/src/b.rs" '    pub fn dds_two();' '    pub fn dds_two();\n    pub fn dds_three();'
expect_fail 'a new declaration in an extern block' \
  'src/b.rs: functions declared in extern blocks 2 -> 3'
commit_fixtures
gate --update > "$work/out" 2>&1

write_a
gate --update > "$work/out" 2>&1
printf 'pub fn nothing() {}\n' > "$fixture/src/a.rs"
expect_fail 'a file that leaves the inventory' 'src/a.rs: in the inventory, with nothing left'
commit_fixtures
gate --update > "$work/out" 2>&1
expect_pass 'the baseline follows'

printf 'unsafe gate self-test: '
if [ "$failures" -eq 0 ]; then
  printf 'PASS\n'
else
  printf 'FAIL (%s)\n' "$failures"
  exit 1
fi
