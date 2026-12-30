# A word without its name is a mistake.
[CmdletBinding(PositionalBinding=$false)]
param(
    [ValidateSet('build', 'test', 'check', 'gui-test', 'fmt-check')]
    [string]$Task = 'build',
    # Tests what a release ships instead of the quick build.
    [switch]$Release,
    [string]$ArtifactReport
)
$ErrorActionPreference = 'Stop'
$originalPath = $env:PATH
$originalCargoHome = $env:CARGO_HOME
$originalRustFlags = $env:CARGO_ENCODED_RUSTFLAGS
Push-Location $PSScriptRoot
try {
    $cargoOptions = @('--locked')
    $testProfile = if ($Release) { 'release' } else { 'quick' }
    if (Test-Path '.tools\rust\bin\cargo.exe') {
        $env:PATH = "$PSScriptRoot\.tools\rust\bin;C:\msys64\mingw64\bin;$env:PATH"
        $env:CARGO_HOME = "$PSScriptRoot\.cargo-home"
        if (Test-Path '.tools\cargo-local.toml') {
            $cargoOptions += @('--offline', '--config', '.tools/cargo-local.toml')
        }
    }
    # Panic messages name source files. Keep this computer's folders out of them; the last match wins.
    $cargoFolder = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
    $rustFlags = @(if ($originalRustFlags) { $originalRustFlags -split [char]0x1f }
        elseif ($env:RUSTFLAGS) { -split $env:RUSTFLAGS })
    $rustFlags += "--remap-path-prefix=$PSScriptRoot=glissade", "--remap-path-prefix=$cargoFolder=cargo"
    $env:CARGO_ENCODED_RUSTFLAGS = $rustFlags -join [char]0x1f
    switch ($Task) {
        'build' {
            if ($ArtifactReport) {
                & cargo build --release --message-format=json-render-diagnostics @cargoOptions |
                    Set-Content -LiteralPath $ArtifactReport -Encoding UTF8
            } else {
                & cargo build --release @cargoOptions
            }
        }
        'test' { & cargo test --profile $testProfile @cargoOptions }
        'check' { & cargo check @cargoOptions }
        'fmt-check' { & rustfmt --check --edition 2024 build.rs src/main.rs }
        # Its own target folder, so the test build never replaces the app.
        'gui-test' {
            & cargo build --profile $testProfile --features self-test --target-dir target/self-test @cargoOptions
            if ($LASTEXITCODE -ne 0) { throw 'GUI test build failed.' }
            # Read by the tests, also by those that are started by hand afterwards.
            [IO.File]::WriteAllText("$PSScriptRoot\target\self-test\profile.txt", $testProfile)
            & python gui_test.py
        }
    }
    if ($LASTEXITCODE -ne 0) { throw "Task '$Task' failed with exit code $LASTEXITCODE." }
} finally {
    $env:PATH = $originalPath
    $env:CARGO_HOME = $originalCargoHome
    $env:CARGO_ENCODED_RUSTFLAGS = $originalRustFlags
    Pop-Location
}
