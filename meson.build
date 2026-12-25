# Drives the Flatpak bundle build. Development uses cargo directly. No project version: Cargo.toml is the only place to bump.
project('hindsight', version: 'unversioned', license: 'GPL-3.0-or-later', meson_version: '>=1.0')

app_id = 'io.github.ykgmfq.Hindsight'
pkg = 'packaging/flatpak'
licensedir = get_option('datadir') / 'licenses' / app_id

cargo = find_program('cargo')
sh = find_program('sh')

# Modules both executables use are one shared library (hindsight-shared), and with it the Rust standard library.
# cargo-build stays stable: --artifact-dir is nightly-only, so the results are copied out of the target dir.
executables = custom_target(
  'executables',
  output: ['hindsight-app', 'hindsight', 'libhindsight.so'],
  console: true,
  build_always_stale: true,
  command: [
    sh, '-c',
    'RUSTFLAGS="-C prefer-dynamic" "$1" build --release --locked -p hindsight-app -p hindsight-cli --features hindsight-app/shared,hindsight-cli/shared --manifest-path "$2/Cargo.toml" --target-dir "$3" && cp "$3/release/hindsight-app" "$4" && cp "$3/release/hindsight" "$5" && cp "$3/release/libhindsight.so" "$6"',
    'cargo-build', cargo, meson.project_source_root(), meson.project_build_root() / 'cargo-target', '@OUTPUT0@', '@OUTPUT1@', '@OUTPUT2@',
  ],
  build_by_default: true,
  install: true,
  install_dir: [get_option('bindir'), get_option('bindir'), get_option('libdir')],
  install_mode: 'rwxr-xr-x',
)

# The standard library carries a hash in its name, which only the toolchain knows.
libstd = run_command(sh, '-c', 'ls "$(rustc --print target-libdir)"/libstd-*.so', check: true).stdout().strip()
install_data(libstd, install_dir: get_option('libdir'))

third_party = custom_target(
  'third-party',
  output: 'third-party.tsv',
  capture: true,
  command: [files('tools/third-party.sh')],
  build_by_default: true,
  install: true,
  install_dir: licensedir,
)

install_data(pkg / f'@app_id@.desktop', install_dir: get_option('datadir') / 'applications')
install_data(pkg / 'icons' / f'@app_id@.svg', install_dir: get_option('datadir') / 'icons/hicolor/scalable/apps')
install_data(pkg / 'icons' / f'@app_id@-symbolic.svg', install_dir: get_option('datadir') / 'icons/hicolor/symbolic/apps')
install_data(pkg / f'@app_id@.metainfo.xml', install_dir: get_option('datadir') / 'metainfo')
install_data('LICENSE', 'crates/hindsight-notation/BRAVURA-OFL.txt', install_dir: licensedir)

# Checks, run by `ninja test` (the bundle build sets run-tests).
appstreamcli = find_program('appstreamcli')
desktop_file_validate = find_program('desktop-file-validate')

test(
  'metadata-appstream',
  appstreamcli,
  args: ['validate', '--no-net', '--pedantic', meson.project_source_root() / pkg / f'@app_id@.metainfo.xml'],
)
test(
  'metadata-desktop',
  desktop_file_validate,
  args: [meson.project_source_root() / pkg / f'@app_id@.desktop'],
)
# Both executables must load the shared library instead of carrying their own copy.
test(
  'shared',
  sh,
  args: ['-c', 'for f; do readelf -d "$f" | grep -q "NEEDED.*libhindsight" || exit 1; done', 'shared', executables[0], executables[1]],
)
test(
  'decode',
  cargo,
  args: [
    'test', '--release', '--locked', '-p', 'hindsight-io',
    '--manifest-path', meson.project_source_root() / 'Cargo.toml',
    '--target-dir', meson.project_build_root() / 'cargo-target',
  ],
  # Decoding the fixtures compiles the test binary the first time; the default 30 s is too short.
  timeout: 1800,
)
test(
  'encode',
  cargo,
  args: [
    'test', '--release', '--locked', '-p', 'hindsight-io', '--test', 'opus_writer',
    '--manifest-path', meson.project_source_root() / 'Cargo.toml',
    '--target-dir', meson.project_build_root() / 'cargo-target',
  ],
  # Writes a short Opus file and reads it back, so a runtime without the Opus encoder fails the build and not a player's recording.
  timeout: 1800,
)
