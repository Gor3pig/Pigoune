#!/usr/bin/env bash
set -uo pipefail
cd "$(dirname "$0")"

failures=()

step() {
    local label="$1"
    shift
    printf '\n\033[1;34m▶ %s\033[0m\n' "$label"
    if "$@"; then
        printf '\033[1;32m✔ %s\033[0m\n' "$label"
    else
        printf '\033[1;31m✘ %s\033[0m\n' "$label"
        failures+=("$label")
    fi
}

no_comments_in_sources() {
    local found
    found=$(git ls-files --cached --others --exclude-standard -- '*.rs' '*.blp' \
        | xargs -r grep -nE '^\s*(//|/\*)|[;,{}()]\s*(//|/\*)' || true)
    if [ -n "$found" ]; then
        printf '%s\n' "$found"
        return 1
    fi
}

no_long_dashes() {
    local found
    found=$(git ls-files --cached --others --exclude-standard \
        | xargs -r grep -nIE $'\xe2\x80\x94|\xe2\x80\x93' || true)
    if [ -n "$found" ]; then
        printf '%s\n' "$found"
        return 1
    fi
}

validate_desktop_file() {
    local workdir
    workdir=$(mktemp -d)
    cp data/io.github.gor3pig.Pigoune.desktop.in "$workdir/io.github.gor3pig.Pigoune.desktop"
    desktop-file-validate "$workdir/io.github.gor3pig.Pigoune.desktop"
    local status=$?
    rm -rf "$workdir"
    return $status
}

validate_metainfo() {
    local workdir
    workdir=$(mktemp -d)
    cp data/io.github.gor3pig.Pigoune.metainfo.xml.in "$workdir/io.github.gor3pig.Pigoune.metainfo.xml"
    appstreamcli validate --no-net --explain "$workdir/io.github.gor3pig.Pigoune.metainfo.xml"
    local status=$?
    rm -rf "$workdir"
    return $status
}

translatable_files_are_listed() {
    local missing=0 file
    while IFS= read -r file; do
        if ! grep -qxF "$file" po/POTFILES.in; then
            printf 'Missing from po/POTFILES.in: %s\n' "$file"
            missing=1
        fi
    done < <(git ls-files --cached --others --exclude-standard -- '*.blp' '*.rs' \
        | xargs -r grep -lE '(^|[^A-Za-z_])(_|C_|gettext|pgettext|ngettext)\(' \
        | grep -v '/build\.rs$')
    return $missing
}

french_guillemets_use_non_breaking_spaces() {
    local found
    found=$(grep -nF -e '« ' -e ' »' po/fr.po || true)
    if [ -n "$found" ]; then
        printf 'po/fr.po: use a non-breaking space inside « » on these lines:\n%s\n' "$found"
        return 1
    fi
}

french_typography_is_consistent() {
    local found
    found=$(grep -nP '^msgstr ".*(\w\x27\w| [:?!;](\s|\\n|"|$)|[Pp]ixellis)' po/fr.po || true)
    if [ -n "$found" ]; then
        printf 'po/fr.po: use a typographic apostrophe, a non-breaking space before : ? ! ; and the spelling pixelisation on these lines:\n%s\n' "$found"
        return 1
    fi
}

french_documents_use_french_typography() {
    local document found status=0
    for document in README.fr.md help/fr/README.md website/fr/index.html; do
        found=$(sed -E -e '/^```/,/^```/s/.*//' -e '/<pre>/,/<\/pre>/s/.*//' \
            -e 's/`[^`]*`/x/g' -e 's/<code>[^<]*<\/code>/x/g' -e 's/<[^>]*>//g' "$document" \
            | grep -nP '\w\x27[\w*]|\S [:;?!»](\s|\*|\)|$)|« ' || true)
        if [ -n "$found" ]; then
            printf '%s: use a typographic apostrophe and a non-breaking space before : ; ? ! » and after « on these lines:\n%s\n' "$document" "$found"
            status=1
        fi
    done
    return $status
}

FULLY_TRANSLATED_LANGUAGE=fr

translations_are_complete() {
    local workdir language statistics incomplete=0
    workdir=$(mktemp -d)
    xgettext --files-from=po/POTFILES.in --from-code=UTF-8 \
        --keyword=_ --keyword=C_:1c,2 --keyword=gettext --keyword=pgettext:1c,2 \
        --keyword=ngettext:1,2 --package-name=pigoune \
        --output="$workdir/pigoune.pot" 2>/dev/null
    for language in $(cat po/LINGUAS); do
        msgmerge --quiet --no-fuzzy-matching "po/$language.po" "$workdir/pigoune.pot" \
            --output-file="$workdir/$language.po"
        if [ "$language" = "$FULLY_TRANSLATED_LANGUAGE" ]; then
            statistics=$(msgfmt --check --statistics --output-file=/dev/null "$workdir/$language.po" 2>&1) || incomplete=1
        else
            msggrep --location='crates/*/*/*' "$workdir/$language.po" --output-file="$workdir/$language-interface.po"
            statistics=$(msgfmt --check --statistics --output-file=/dev/null "$workdir/$language-interface.po" 2>&1) || incomplete=1
            if msggrep --location='data/*' "$workdir/$language.po" | msgattrib --translated --no-obsolete | grep -q '^msgid "[^"]'; then
                statistics="$statistics; only the interface may be translated, not data/"
                incomplete=1
            fi
        fi
        printf '%s: %s\n' "$language" "$statistics"
        if grep -qE 'non traduit|untranslated|approximati|fuzzy' <<<"$statistics"; then
            incomplete=1
        fi
    done
    rm -rf "$workdir"
    return $incomplete
}

tests_with_a_virtual_display() {
    if ! command -v gtk4-broadwayd >/dev/null; then
        printf 'gtk4-broadwayd is missing: the rendering tests are skipped\n'
        cargo test --workspace --quiet
        return
    fi
    local display=":$((200 + RANDOM % 700))"
    local runtime="${XDG_RUNTIME_DIR:-}" own_runtime=""
    if [[ -z "$runtime" ]]; then
        own_runtime=$(mktemp -d)
        chmod 700 "$own_runtime"
        runtime="$own_runtime"
    fi
    XDG_RUNTIME_DIR="$runtime" gtk4-broadwayd "$display" >/dev/null 2>&1 &
    local server=$!
    sleep 1
    XDG_RUNTIME_DIR="$runtime" GDK_BACKEND=broadway BROADWAY_DISPLAY="$display" \
        PIGOUNE_REQUIRE_RENDER_TESTS=1 cargo test --workspace --quiet
    local status=$?
    kill "$server" 2>/dev/null
    [[ -n "$own_runtime" ]] && rm -rf "$own_runtime"
    return $status
}

step "Formatting (rustfmt)" cargo fmt --all --check
step "Strict lints (clippy)" cargo clippy --workspace --all-targets --quiet -- -D warnings
step "Tests" tests_with_a_virtual_display
step "No comments in the code" no_comments_in_sources
step "Plain hyphens only" no_long_dashes
step "Desktop entry" validate_desktop_file
step "AppStream metainfo" validate_metainfo
step "Translatable files are listed" translatable_files_are_listed
step "Translations are complete" translations_are_complete
step "French guillemets" french_guillemets_use_non_breaking_spaces
step "French typography" french_typography_is_consistent
step "French documents" french_documents_use_french_typography

printf '\n'
if [ ${#failures[@]} -eq 0 ]; then
    printf '\033[1;32m✅ All checks passed.\033[0m\n'
else
    printf '\033[1;31m❌ To fix: %s\033[0m\n' "${failures[*]}"
    exit 1
fi
