# Import MSVC environment
$vcvars = 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
$envOutput = cmd /c "`"$vcvars`" && set" 2>$null
foreach ($line in $envOutput) {
    if ($line -match '^([^=]+)=(.*)$') {
        [System.Environment]::SetEnvironmentVariable($matches[1], $matches[2], 'Process')
    }
}

# Add Strawberry Perl and Cargo to front of PATH
$env:PATH = "C:\Strawberry\perl\bin;C:\Strawberry\perl\site\bin;C:\Users\User\.cargo\bin;" + $env:PATH

# Run cargo check
Set-Location 'C:\Users\User\Challenge\mail-agent'
$output = cargo check --manifest-path src-tauri\Cargo.toml 2>&1
$output | Out-File -FilePath 'C:\Users\User\Challenge\mail-agent\build_output.txt' -Encoding utf8
Write-Host "Exit code: $LASTEXITCODE"
exit $LASTEXITCODE
