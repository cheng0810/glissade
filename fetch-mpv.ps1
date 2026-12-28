# Downloads the libmpv build that Glissade is developed against, into .tools/mpv.
$ErrorActionPreference = 'Stop'
$name = 'mpv-dev-x86_64-20261210-git-afd386480c.7z'
$hash = '9f7cb0c52e4e1297aa5ab2e33fe59273b81646a8d93b9361042d8d4c875d3af5'
$urls = "https://github.com/shinchiro/mpv-winbuild-cmake/releases/download/20261210/$name",
    # The builds above are removed after some weeks.
    "https://github.com/cheng0810/glissade/releases/download/mpv-20261210/$name"
$archive = Join-Path $PSScriptRoot ".tools\mpv-dl\$name"
$target = Join-Path $PSScriptRoot '.tools\mpv'
New-Item -ItemType Directory -Force (Split-Path $archive), $target | Out-Null
if (-not (Test-Path $archive)) {
    [Net.ServicePointManager]::SecurityProtocol = 'Tls12'
    foreach ($url in $urls) {
        try { Invoke-WebRequest $url -OutFile $archive -UseBasicParsing; break }
        catch { Write-Warning "$url could not be downloaded: $_" }
    }
    if (-not (Test-Path $archive)) { throw "Unable to download $name." }
}
if ((Get-FileHash $archive -Algorithm SHA256).Hash -ne $hash) { throw "Unexpected checksum: $archive" }
# The tar in Windows 10 cannot read this archive.
$tools = '7z', 'C:\Program Files\7-Zip\7z.exe', 'C:\msys64\mingw64\bin\bsdtar.exe'
$tool = $tools | Where-Object { Get-Command $_ -ErrorAction SilentlyContinue } | Select-Object -First 1
if (-not $tool) { throw 'Install 7-Zip, then run this again.' }
if ($tool -like '*bsdtar*') { & $tool -xf $archive -C $target } else { & $tool x -y "-o$target" $archive | Out-Null }
if ($LASTEXITCODE -ne 0) { throw 'Unable to extract libmpv.' }
Write-Host "Ready: $target\libmpv-2.dll"
