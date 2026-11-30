param([switch]$Offline)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
$manifest = Join-Path $root 'src-tauri/Cargo.toml'
$arguments = @('test','--release','--locked','--manifest-path',$manifest,'--lib','--no-run','--message-format=json')
if ($Offline) { $arguments += '--offline' }
$artifacts = @(& cargo @arguments | ForEach-Object { $_ | ConvertFrom-Json })
if ($LASTEXITCODE) { throw 'Rust test compilation failed' }
$binary = $artifacts | Where-Object { $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.executable } | Select-Object -Last 1 -ExpandProperty executable
if (!$binary) { throw 'Rust test executable was not returned by Cargo' }
$mt = Get-Command mt.exe -ErrorAction SilentlyContinue
if (!$mt) { throw 'Run from a Visual Studio Developer PowerShell with Windows SDK mt.exe available' }
$temp = Join-Path ([IO.Path]::GetTempPath()) ('JishiFlow-tests-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $temp | Out-Null
$test = Join-Path $temp 'tests.exe'
$xml = Join-Path $temp 'common-controls.manifest'
try {
    Copy-Item -LiteralPath $binary -Destination $test
    # Tauri embeds this manifest in the app binary, but not in Cargo's lib-test executable.
    [IO.File]::WriteAllText($xml, '<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*" /></dependentAssembly></dependency></assembly>')
    & $mt.Source -nologo -manifest $xml "-outputresource:$test;#1"
    if ($LASTEXITCODE) { throw 'Could not embed test-only Common Controls manifest' }
    & $test --nocapture
    if ($LASTEXITCODE) { throw 'Rust tests failed' }
} finally {
    Remove-Item -LiteralPath $test,$xml -ErrorAction SilentlyContinue
    Remove-Item -LiteralPath $temp -ErrorAction SilentlyContinue
}
