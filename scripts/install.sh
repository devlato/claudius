#!/bin/sh
# Installs ludwie from a GitHub release on macOS or Linux.
#
#   curl -fsSL https://github.com/devlato/claudius/releases/latest/download/install.sh | sh
#   curl -fsSL https://github.com/devlato/claudius/releases/latest/download/install.sh | sh -s -- --yes    # also download the packs and models
#
# Options:
#   -y, --yes     run `ludwie setup` afterwards without asking (the sample packs and the listening models, ~3 GB)
#   --no-setup    do not offer to run it
#   --headless    on Linux, install the build without the studio window, which needs neither ALSA nor a display
#                 (`ludwie serve` still serves the web studio); it is picked anyway when ALSA is not installed
#   --no-app      on macOS, install the command-line programs only, without the ludwie app
#
# Environment:
#   LUDWIE_VERSION       the version to install, e.g. 0.2.0 (default: the latest release)
#   LUDWIE_INSTALL_DIR   where the binaries go (default: ~/.local/bin); the web studio goes to
#                          <that>/../share/ludwie/web, which is where ludwie looks for it
#   LUDWIE_APP_DIR       on macOS, where ludwie.app goes (default: /Applications, or ~/Applications when
#                          /Applications is not writable); the programs in the bin folder are links into it
#   LUDWIE_DOWNLOAD_URL  where the archives and SHA256SUMS are, an https:// address (default: the GitHub release)

# Everything happens in main, so a download cut short runs nothing.

set -eu

REPO=devlato/claudius
# the oldest glibc the Linux builds run on (ONNX Runtime's prebuilt library needs 2.38)
MIN_GLIBC=2.38

say() {
    printf 'ludwie: %s\n' "$*"
}

fail() {
    printf 'ludwie: error: %s\n' "$*" >&2
    exit 1
}

has() {
    command -v "$1" >/dev/null 2>&1
}

download() {
    if has curl; then
        curl -fsSL --proto '=https' --tlsv1.2 --retry 3 -o "$2" "$1"
    elif has wget; then
        wget --https-only -q -O "$2" "$1"
    else
        fail "needs curl or wget to download"
    fi
}

sha256() {
    if has sha256sum; then
        sha256sum "$1" | cut -d ' ' -f 1
    elif has shasum; then
        shasum -a 256 "$1" | cut -d ' ' -f 1
    elif has openssl; then
        openssl dgst -sha256 -r "$1" | cut -d ' ' -f 1
    else
        fail "needs sha256sum, shasum or openssl to check the download"
    fi
}

target() {
    arch=$(uname -m)
    case $arch in
        x86_64 | amd64) arch=x86_64 ;;
        arm64 | aarch64) arch=aarch64 ;;
        *) fail "there is no build for $arch; build from source: https://github.com/$REPO" ;;
    esac
    case $(uname -s) in
        Darwin)
            # a shell under Rosetta reports x86_64 on Apple silicon
            if [ "$arch" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
                arch=aarch64
            fi
            echo "$arch-apple-darwin"
            ;;
        Linux)
            check_glibc
            echo "$arch-unknown-linux-gnu"
            ;;
        MINGW* | MSYS* | CYGWIN*) fail "on Windows, run this in PowerShell: irm https://github.com/$REPO/releases/latest/download/install.ps1 | iex" ;;
        *) fail "there is no build for $(uname -s); build from source: https://github.com/$REPO" ;;
    esac
}

check_glibc() {
    glibc=$(getconf GNU_LIBC_VERSION 2>/dev/null | cut -d ' ' -f 2) || glibc=
    [ -n "$glibc" ] || fail "the Linux builds need glibc (musl systems such as Alpine are not supported)"
    major=${glibc%%.*}
    minor=${glibc#*.}
    minor=${minor%%.*}
    if [ "$major" -lt "${MIN_GLIBC%%.*}" ] || { [ "$major" -eq "${MIN_GLIBC%%.*}" ] && [ "$minor" -lt "${MIN_GLIBC#*.}" ]; }; then
        fail "this system has glibc $glibc and the Linux builds need $MIN_GLIBC or newer (Ubuntu 24.04, Debian 13, Fedora 39 and later)"
    fi
}

# whether ALSA's libasound.so.2, which the build with the studio window links, is installed
has_alsa() {
    for ldconfig in ldconfig /sbin/ldconfig /usr/sbin/ldconfig; do
        if libraries=$("$ldconfig" -p 2>/dev/null); then
            case $libraries in
                *libasound.so.2*) return 0 ;;
                *) return 1 ;;
            esac
        fi
    done
    for lib in /usr/lib/*-linux-gnu/libasound.so.2 /lib/*-linux-gnu/libasound.so.2 /usr/lib64/libasound.so.2 /usr/lib/libasound.so.2; do
        [ -e "$lib" ] && return 0
    done
    return 1
}

# the archive in the SHA256SUMS file $1 whose name ends with $2
archive_in() {
    awk -v suffix="$2" 'substr($2, length($2) - length(suffix) + 1) == suffix { print $2; exit }' "$1"
}

path_advice() {
    case ":$PATH:" in
        *":$1:"*) return ;;
    esac
    say "$1 is not on your PATH. Add it with:"
    case ${SHELL:-} in
        */zsh) echo "  echo 'export PATH=\"$1:\$PATH\"' >> ~/.zshrc && exec zsh" ;;
        */bash)
            # Terminal on macOS starts login shells, which read ~/.bash_profile
            rc=~/.bashrc
            [ "$(uname -s)" = Darwin ] && rc=~/.bash_profile
            echo "  echo 'export PATH=\"$1:\$PATH\"' >> $rc && exec bash"
            ;;
        */fish) echo "  fish_add_path $1" ;;
        *) echo "  export PATH=\"$1:\$PATH\"    (in your shell's startup file)" ;;
    esac
}

# ludwie.app from the release's disk image for this Mac into Applications, with the command-line programs as links
# into it. curl, unlike a browser, does not mark what it downloads for Gatekeeper, so the app opens without a warning
# even where a release is not notarized (those before 0.8.0, a build of one's own).
install_app() {
    image=$1
    expected=$(awk -v file="$image" '$2 == file { print $1; exit }' "$tmp/SHA256SUMS")
    version=${image#ludwie-}
    version=${version%-*-apple-darwin.dmg}
    say "downloading ludwie $version, the Mac app"
    download "$base/$image" "$tmp/$image" || fail "could not download $base/$image"
    actual=$(sha256 "$tmp/$image")
    [ "$actual" = "$expected" ] || fail "$image does not match SHA256SUMS (expected $expected, got $actual); nothing was installed"
    say "checksum ok"
    hdiutil attach -quiet -nobrowse -readonly -noautoopen -mountpoint "$tmp/image" "$tmp/$image" || fail "could not open $image"
    # ludwie.app (Claudius.app in the disk images of 0.16 and before, claudius.app in those of 0.2 and before)
    bundle=
    for found in "$tmp/image"/*.app; do
        [ -d "$found" ] && bundle=$(basename "$found")
    done
    [ -n "$bundle" ] || fail "$image has no app"
    mkdir -p "$apps" "$bin_dir"
    rm -rf "$apps/.ludwie.app.new"
    ditto "$tmp/image/$bundle" "$apps/.ludwie.app.new"
    hdiutil detach -quiet "$tmp/image" || true
    # the app by its names before the rename goes too: ludwie.app is the same app (design 0031)
    rm -rf "$apps/ludwie.app" "$apps/Claudius.app" "$apps/claudius.app"
    mv "$apps/.ludwie.app.new" "$apps/$bundle"
    app_path=$apps/$bundle
    # the main program: ludwie in ludwie.app, Claudius in Claudius.app, claudius in the claudius.app of 0.2 and before
    main=$(/usr/libexec/PlistBuddy -c "Print :CFBundleExecutable" "$app_path/Contents/Info.plist")
    ln -sf "$app_path/Contents/MacOS/$main" "$bin_dir/ludwie"
    ln -sf "$app_path/Contents/MacOS/ludwie-packs" "$bin_dir/ludwie-packs"
    old_names
    # the app has the web studio inside, which the programs find through the links
    rm -rf "$web_dir"
}

# the command-line programs and the web studio from the release's archive for this system
install_archive() {
    variant=
    [ "$headless" = no ] || variant=-headless
    archive=$(archive_in "$tmp/SHA256SUMS" "-$target$variant.tar.gz")
    if [ -z "$archive" ] && [ "$headless" = auto ]; then
        say "ALSA's libasound.so.2 is not installed, and this release has no headless build to use instead"
        headless=no
        variant=
        archive=$(archive_in "$tmp/SHA256SUMS" "-$target.tar.gz")
    fi
    [ -n "$archive" ] || fail "the release at $base has no ${variant:+headless }build for $target; build from source: https://github.com/$REPO"
    expected=$(awk -v file="$archive" '$2 == file { print $1; exit }' "$tmp/SHA256SUMS")
    version=${archive#ludwie-}
    version=${version%"-$target$variant.tar.gz"}

    case $headless in
        asked) say "downloading ludwie $version for $target, the headless build (no studio window)" ;;
        auto) say "downloading ludwie $version for $target, the headless build (no studio window), because ALSA's libasound.so.2 is not installed" ;;
        *) say "downloading ludwie $version for $target" ;;
    esac
    download "$base/$archive" "$tmp/$archive" || fail "could not download $base/$archive"
    actual=$(sha256 "$tmp/$archive")
    [ "$actual" = "$expected" ] || fail "$archive does not match SHA256SUMS (expected $expected, got $actual); nothing was installed"
    say "checksum ok"

    tar -xzf "$tmp/$archive" -C "$tmp"
    unpacked=$tmp/${archive%.tar.gz}
    [ -x "$unpacked/bin/ludwie" ] || fail "$archive has no bin/ludwie"

    mkdir -p "$bin_dir" "$prefix/share/ludwie"
    for file in "$unpacked"/bin/*; do
        # the archive's links are its programs by their names before the rename, for the updaters of 0.16 and before
        [ -L "$file" ] && continue
        # a new file moved into place, so a running ludwie keeps its old one
        cp "$file" "$bin_dir/.$(basename "$file").new"
        chmod 755 "$bin_dir/.$(basename "$file").new"
        mv -f "$bin_dir/.$(basename "$file").new" "$bin_dir/$(basename "$file")"
    done
    rm -rf "$web_dir"
    cp -R "$unpacked/share/ludwie/web" "$web_dir"
    # the web studio where an install before the rename put it
    rm -rf "$prefix/share/claudius/web"
    rmdir "$prefix/share/claudius" 2>/dev/null || true
    old_names
}

# the programs by their names before the rename, where an earlier install made them: links to ludwie's now, so that
# an assistant or a script that runs `claudius` keeps working (design 0031)
old_names() {
    for old in claudius claudius-packs; do
        new=ludwie${old#claudius}
        if [ -L "$bin_dir/$old" ] || [ -e "$bin_dir/$old" ]; then
            ln -sf "$new" "$bin_dir/.$old.new"
            mv -f "$bin_dir/.$old.new" "$bin_dir/$old"
        fi
    done
}

cleanup() {
    if [ -d "$tmp/image" ]; then
        hdiutil detach -quiet "$tmp/image" 2>/dev/null || true
    fi
    rm -rf "$tmp"
}

main() {
    yes=no
    setup=ask
    headless=no
    app=yes
    for arg in "$@"; do
        case $arg in
            -y | --yes) yes=yes ;;
            --no-setup) setup=no ;;
            --headless) headless=asked ;;
            --no-app) app=no ;;
            -h | --help)
                # the comment at the top of this file, when it runs from a file
                sed -n '2,/^$/s/^# \{0,1\}//p' "$0" 2>/dev/null || echo "https://github.com/$REPO/blob/main/scripts/install.sh"
                exit 0
                ;;
            *) fail "unknown option $arg (try --help)" ;;
        esac
    done
    has tar || fail "needs tar"

    target=$(target)
    case $target in
        *-linux-gnu)
            if [ "$headless" = no ] && ! has_alsa; then
                headless=auto
            fi
            ;;
        *)
            if [ "$headless" = asked ]; then
                say "macOS has one build, and it runs \`ludwie serve\` without a window as well"
                headless=no
            fi
            ;;
    esac
    # the Intel Mac build has no ears, because ONNX Runtime has no Intel Mac build (xtask/src/dist.rs, NO_EARS)
    ears=yes
    [ "$target" = x86_64-apple-darwin ] && ears=no
    if [ "$ears" = yes ]; then
        downloads="the sample packs and the listening models (about 3 GB)"
    else
        downloads="the sample packs (about 2.2 GB)"
    fi

    version=${LUDWIE_VERSION:-}
    version=${version#v}
    if [ -n "${LUDWIE_DOWNLOAD_URL:-}" ]; then
        base=${LUDWIE_DOWNLOAD_URL%/}
        case $base in
            https://*) ;;
            *) fail "LUDWIE_DOWNLOAD_URL has to be an https:// address" ;;
        esac
    elif [ -n "$version" ]; then
        base=https://github.com/$REPO/releases/download/v$version
    else
        base=https://github.com/$REPO/releases/latest/download
    fi
    bin_dir=${LUDWIE_INSTALL_DIR:-$HOME/.local/bin}
    bin_dir=${bin_dir%/}
    [ -n "$bin_dir" ] || fail "LUDWIE_INSTALL_DIR is /, pick a directory for the binaries"
    case $bin_dir in
        /*) ;;
        *) bin_dir=$PWD/$bin_dir ;;
    esac
    prefix=$(dirname "$bin_dir")
    web_dir=$prefix/share/ludwie/web
    apps=${LUDWIE_APP_DIR:-}
    if [ -z "$apps" ]; then
        apps=$HOME/Applications
        [ -w /Applications ] && apps=/Applications
    fi
    apps=${apps%/}

    tmp=$(mktemp -d)
    trap cleanup EXIT
    trap 'exit 130' INT TERM

    download "$base/SHA256SUMS" "$tmp/SHA256SUMS" || fail "could not download $base/SHA256SUMS"
    image=
    case $target in
        *-apple-darwin)
            if [ "$app" = yes ] && has hdiutil; then
                image=$(archive_in "$tmp/SHA256SUMS" "-$target.dmg")
                [ -n "$image" ] || image=$(archive_in "$tmp/SHA256SUMS" "-universal-apple-darwin.dmg")
                [ -n "$image" ] || say "this release has no Mac app, so only the command-line programs are installed"
            fi
            ;;
    esac
    if [ -n "$image" ]; then
        install_app "$image"
    else
        install_archive
    fi

    if ! "$bin_dir/ludwie" --version >/dev/null 2>"$tmp/run.log"; then
        cat "$tmp/run.log" >&2
        if grep -q libasound "$tmp/run.log"; then
            fail "ludwie is installed in $bin_dir but needs ALSA's libasound.so.2: sudo apt install libasound2t64 (libasound2 on Debian) or sudo dnf install alsa-lib, or run this again with --headless"
        fi
        fail "ludwie is installed in $bin_dir but does not start (the error is above)"
    fi

    if [ "$headless" = no ]; then
        say "installed ludwie $version"
    else
        say "installed ludwie $version, the headless build: no studio window; \`ludwie serve\` runs the studio in your browser"
    fi
    if [ -n "$image" ]; then
        echo "  $app_path (opens the studio)"
        echo "  $bin_dir/ludwie and $bin_dir/ludwie-packs, which run the app's programs"
    else
        echo "  $bin_dir/ludwie"
        echo "  $bin_dir/ludwie-packs"
        echo "  $web_dir (the web studio)"
    fi
    if [ "$ears" = no ]; then
        say "this build has no ears, because ONNX Runtime has no Intel Mac build: verdicts use meters and music theory"
    fi
    path_advice "$bin_dir"
    found=$(command -v ludwie 2>/dev/null || true)
    if [ -n "$found" ] && [ "$found" != "$bin_dir/ludwie" ]; then
        say "note: $found comes first on your PATH, so \`ludwie\` runs that one"
    fi

    # the packs are third-party archives, which tar unpacks with their owners and modes when it runs as root
    if [ "$setup" = ask ] && [ "$(id -u)" -eq 0 ]; then
        say "running as root, so the packs are not downloaded now: run \`ludwie setup\` as the user who makes the music"
        setup=no
    fi
    if [ "$setup" = ask ] && [ "$yes" = no ]; then
        # under `curl ... | sh` the input is this script, so the answer comes from the terminal
        ask=
        if [ -t 0 ]; then
            ask=/dev/stdin
        elif [ -t 1 ] && (: </dev/tty) 2>/dev/null; then
            ask=/dev/tty
        fi
        if [ -n "$ask" ]; then
            printf 'ludwie: download %s now? [Y/n] ' "$downloads"
            read -r answer <"$ask" || answer=n
            case $answer in
                [nN]*) ;;
                *) yes=yes ;;
            esac
        fi
    fi
    if [ "$setup" = ask ] && [ "$yes" = yes ]; then
        "$bin_dir/ludwie" setup --yes </dev/null
    else
        echo
        echo "Next: \`ludwie setup\` downloads $downloads,"
        if [ -n "$image" ]; then
            echo "\`ludwie doctor\` checks the installation, and ludwie in Applications opens the studio."
        elif [ "$headless" = no ]; then
            echo "\`ludwie doctor\` checks the installation, and \`ludwie studio\` opens the studio."
        else
            echo "\`ludwie doctor\` checks the installation, and \`ludwie serve\` runs the studio in your browser."
        fi
    fi

    echo
    if [ -n "$image" ]; then
        echo "To uninstall: rm -r $app_path && rm $bin_dir/ludwie $bin_dir/ludwie-packs"
    else
        echo "To uninstall: rm $bin_dir/ludwie $bin_dir/ludwie-packs && rm -r $web_dir"
    fi
    if [ "$ears" = yes ]; then
        echo "What \`ludwie setup\` downloaded is in ~/.cache/earshot-rs and the packs folder \`ludwie doctor\` shows."
    else
        echo "What \`ludwie setup\` downloaded is in the packs folder \`ludwie doctor\` shows."
    fi
}

main "$@"
