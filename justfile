# mind — common tasks. `just` lists them.

set shell := ["bash", "-euo", "pipefail", "-c"]

bin_dir := env_var_or_default("BIN_DIR", env_var("HOME") + "/.local/bin")
app_dir := "/Applications/mind.app"

# List the recipes
default:
    @just --list --unsorted

# Build the app and mindctl (release)
build:
    cargo build --release -p mindproject -p mindctl

# Build without optimizations (faster to compile)
build-debug:
    cargo build -p mindproject -p mindctl

# Run the app, e.g. `just run examples/v0.1-scope.mind`
run *maps:
    cargo run --release -p mindproject -- {{maps}}

# Run a debug build of the app
run-debug *maps:
    cargo run -p mindproject -- {{maps}}

# Run mindctl from source, e.g. `just ctl examples -d 1`
ctl *args:
    cargo run -q --release -p mindctl -- {{args}}

# Run every test (app and mindctl)
test:
    cargo test --workspace

# Render every node style and the text exports to PNG/TXT/RTF/DOCX for checking by eye
samples dir="/tmp/mind-samples":
    MIND_SAMPLES={{dir}} cargo test -p mindproject samples -- --ignored
    @echo "Samples in {{dir}}"

# Lint with clippy
lint:
    cargo clippy --workspace --all-targets

# Remove build output: target/, dist/ and mindctl builds in .tools/
clean:
    cargo clean
    rm -rf dist .tools

# Build dist/mind.app and the DMG; pass options through, e.g. `just dmg --universal --adhoc`
dmg *opts:
    scripts/make-dmg.sh {{opts}}

# Universal (Apple Silicon + Intel) DMG
dmg-universal:
    scripts/make-dmg.sh --universal

# Build the app, copy it to /Applications and link mindctl into ~/.local/bin
install: (dmg)
    rm -rf "{{app_dir}}"
    ditto dist/mind.app "{{app_dir}}"
    mkdir -p "{{bin_dir}}"
    ln -sf "{{app_dir}}/Contents/MacOS/mindctl" "{{bin_dir}}/mindctl"
    @echo "Installed {{app_dir}} and {{bin_dir}}/mindctl"
    @case ":$PATH:" in *":{{bin_dir}}:"*) ;; *) echo "Note: {{bin_dir}} is not on your PATH; add it to ~/.zshrc." ;; esac

# Install only mindctl into ~/.local/bin, built from source (no app)
install-cli:
    cargo install --path cli --root "$(dirname "{{bin_dir}}")" --force
    @echo "Installed {{bin_dir}}/mindctl"

# Remove the installed app and the mindctl link
uninstall:
    rm -rf "{{app_dir}}"
    rm -f "{{bin_dir}}/mindctl"
