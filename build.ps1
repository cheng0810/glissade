param(
    [ValidateSet('build', 'test', 'check', 'gui-test', 'fmt-check')]
    [string]$Task = 'build'
)
$ErrorActionPreference = 'Stop'
$originalPath = $env:PATH
$originalCargoHome = $env:CARGO_HOME
Push-Location $PSScriptRoot
try {
    $cargoOptions = @('--locked')
    if (Test-Path '.tools\rust\bin\cargo.exe') {
        $env:PATH = "$PSScriptRoot\.tools\rust\bin;C:\msys64\mingw64\bin;$env:PATH"
        $env:CARGO_HOME = "$PSScriptRoot\.cargo-home"
        if (Test-Path '.tools\cargo-local.toml') {
            $cargoOptions += @('--offline', '--config', '.tools/cargo-local.toml')
        }
    }
    switch ($Task) {
        'build' { & cargo build --release @cargoOptions }
        'test' { & cargo test --release @cargoOptions }
        'check' { & cargo check @cargoOptions }
        'fmt-check' { & rustfmt --check --edition 2024 build.rs src/main.rs }
        # Its own target folder, so the test build never replaces the app.
        'gui-test' {
            & cargo build --release --features self-test --target-dir target/self-test @cargoOptions
            if ($LASTEXITCODE -ne 0) { throw 'GUI test build failed.' }
            & python gui_test.py
        }
    }
    if ($LASTEXITCODE -ne 0) { throw "Task '$Task' failed with exit code $LASTEXITCODE." }
} finally {
    $env:PATH = $originalPath
    $env:CARGO_HOME = $originalCargoHome
    Pop-Location
}
