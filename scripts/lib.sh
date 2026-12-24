# Shared helpers, sourced by the other scripts.

# Creates a fresh target/PREFIX.XXXXXXXX directory and keeps only the newest ones.
new_run_dir() {
    local prefix=$1 keep=10
    mkdir -p target
    mktemp -d "target/$prefix.XXXXXXXX"
    find target -maxdepth 1 -type d -name "$prefix.????????" -printf '%T@ %p\0' |
        sort -zrn | tail -zn "+$((keep + 1))" | cut -zd ' ' -f 2- | xargs -0r rm -rf --
}

# Prints a Cargo log without progress and success lines, limited to 150 lines.
show_failures() {
    local log=$1
    awk -v limit=150 -v log_path="$log" '
        /^ +(Compiling|Checking|Finished|Running|Doc-tests|Downloading|Downloaded|Updating|Locking|Blocking|Fresh|Dirty) / { next }
        /^running [0-9]+ tests?$/ || /^test .* \.\.\. (ok|ignored.*)$/ || /^test result: ok[.]/ { next }
        /^note: run with `RUST_BACKTRACE/ { next }
        /^$/ { if (blank) next; blank = 1 }
        !/^$/ { blank = 0 }
        ++count <= limit { print }
        END { if (count > limit) printf "... %d more lines in %s\n", count - limit, log_path }
    ' "$log" >&2
}

# Prints test totals and fails if no test was executed.
test_summary() {
    awk '/^test result:/ { passed += $4; failed += $6; ignored += $8; filtered += $12 }
         END { printf "Tests: %d passed, %d failed, %d ignored, %d filtered out\n", passed, failed, ignored, filtered
               exit passed + failed == 0 }' "$1"
}
