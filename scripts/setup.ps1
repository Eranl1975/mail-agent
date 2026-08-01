#Requires -Version 5.1
<#
.SYNOPSIS
    Mail Agent — one-command setup for Windows.

.DESCRIPTION
    Checks for and installs all prerequisites needed to run Mail Agent
    (both the Python email scripts and the Tauri desktop application).

    Prerequisites installed (if missing):
      - Python 3.10+          (winget / python.org)
      - Git                   (winget)
      - Node.js 22 LTS        (winget)
      - Rust via rustup        (rustup-init.exe)
      - Strawberry Perl        (winget — needed to build SQLCipher)
      - Visual Studio Build Tools 2022  (winget — C/C++ workload)
      - Python packages: fpdf2, markdown
      - npm dependencies

.EXAMPLE
    .\scripts\setup.ps1
    # or from project root:
    powershell -ExecutionPolicy Bypass -File scripts\setup.ps1
#>

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# ── Helpers ──────────────────────────────────────────────────────────────────

function Write-Step  { param([string]$msg) Write-Host "`n[$script:step/$script:total] $msg" -ForegroundColor Cyan; $script:step++ }
function Write-Ok    { param([string]$msg) Write-Host "  [OK] $msg" -ForegroundColor Green }
function Write-Skip  { param([string]$msg) Write-Host "  [SKIP] $msg — already installed" -ForegroundColor DarkGray }
function Write-Warn  { param([string]$msg) Write-Host "  [WARN] $msg" -ForegroundColor Yellow }
function Write-Fail  { param([string]$msg) Write-Host "  [FAIL] $msg" -ForegroundColor Red }

function Test-Command { param([string]$cmd) return [bool](Get-Command $cmd -ErrorAction SilentlyContinue) }

function Get-WingetAvailable {
    return [bool](Get-Command 'winget' -ErrorAction SilentlyContinue)
}

# ── Main ─────────────────────────────────────────────────────────────────────

$script:step  = 1
$script:total = 9

$projectRoot = Split-Path -Parent (Split-Path -Parent $PSCommandPath)
Push-Location $projectRoot

Write-Host ""
Write-Host "=============================================" -ForegroundColor Cyan
Write-Host "  Mail Agent — Windows Setup" -ForegroundColor Cyan
Write-Host "=============================================" -ForegroundColor Cyan
Write-Host "  Project: $projectRoot"
Write-Host ""

$hasWinget = Get-WingetAvailable
if (-not $hasWinget) {
    Write-Warn "winget not found. Will try alternative install methods."
    Write-Warn "For best results, update your App Installer from the Microsoft Store."
}

# ── 1. Python ────────────────────────────────────────────────────────────────

Write-Step "Checking Python 3.10+"

$pythonCmd = $null
foreach ($candidate in @('python', 'python3', 'py')) {
    if (Test-Command $candidate) {
        $ver = & $candidate --version 2>&1
        if ($ver -match 'Python (\d+)\.(\d+)') {
            $major = [int]$Matches[1]; $minor = [int]$Matches[2]
            if ($major -ge 3 -and $minor -ge 10) {
                $pythonCmd = $candidate
                break
            }
        }
    }
}

if ($pythonCmd) {
    Write-Skip "Python ($pythonCmd — $(& $pythonCmd --version 2>&1))"
} else {
    Write-Host "  Installing Python 3.12..." -ForegroundColor Yellow
    if ($hasWinget) {
        winget install --id Python.Python.3.12 --accept-package-agreements --accept-source-agreements --silent
    } else {
        Write-Fail "Please install Python 3.10+ from https://www.python.org/downloads/"
        Write-Fail "IMPORTANT: Check 'Add Python to PATH' during installation."
        Pop-Location; exit 1
    }
    $pythonCmd = 'python'
    # Refresh PATH
    $env:Path = [System.Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
                [System.Environment]::GetEnvironmentVariable('Path', 'User')
    Write-Ok "Python installed"
}

# ── 2. Git ───────────────────────────────────────────────────────────────────

Write-Step "Checking Git"

if (Test-Command 'git') {
    Write-Skip "Git ($(git --version))"
} else {
    Write-Host "  Installing Git..." -ForegroundColor Yellow
    if ($hasWinget) {
        winget install --id Git.Git --accept-package-agreements --accept-source-agreements --silent
    } else {
        Write-Fail "Please install Git from https://git-scm.com/downloads"
        Pop-Location; exit 1
    }
    $env:Path = [System.Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
                [System.Environment]::GetEnvironmentVariable('Path', 'User')
    Write-Ok "Git installed"
}

# ── 3. Node.js ───────────────────────────────────────────────────────────────

Write-Step "Checking Node.js 22+"

$nodeOk = $false
if (Test-Command 'node') {
    $nodeVer = (node --version) -replace 'v', ''
    $nodeMajor = [int]($nodeVer.Split('.')[0])
    if ($nodeMajor -ge 22) { $nodeOk = $true }
}

if ($nodeOk) {
    Write-Skip "Node.js (v$nodeVer)"
} else {
    Write-Host "  Installing Node.js 22 LTS..." -ForegroundColor Yellow
    if ($hasWinget) {
        winget install --id OpenJS.NodeJS.LTS --accept-package-agreements --accept-source-agreements --silent
    } else {
        Write-Fail "Please install Node.js 22+ from https://nodejs.org/"
        Pop-Location; exit 1
    }
    $env:Path = [System.Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
                [System.Environment]::GetEnvironmentVariable('Path', 'User')
    Write-Ok "Node.js installed"
}

# ── 4. Rust ──────────────────────────────────────────────────────────────────

Write-Step "Checking Rust (rustc 1.80+)"

$rustOk = $false
if (Test-Command 'rustc') {
    $rustVer = (rustc --version) -replace 'rustc ', ''
    $rustParts = $rustVer.Split('.')
    $rustMajor = [int]$rustParts[0]; $rustMinor = [int]$rustParts[1]
    if ($rustMajor -ge 1 -and $rustMinor -ge 80) { $rustOk = $true }
}

if ($rustOk) {
    Write-Skip "Rust ($rustVer)"
} else {
    Write-Host "  Installing Rust via rustup..." -ForegroundColor Yellow
    $rustupInit = "$env:TEMP\rustup-init.exe"
    Invoke-WebRequest -Uri 'https://win.rustup.rs/x86_64' -OutFile $rustupInit -UseBasicParsing
    & $rustupInit -y --default-toolchain stable 2>&1 | Out-Null
    $env:Path += ";$env:USERPROFILE\.cargo\bin"
    Remove-Item $rustupInit -Force -ErrorAction SilentlyContinue
    Write-Ok "Rust installed"
}

# ── 5. Strawberry Perl ──────────────────────────────────────────────────────

Write-Step "Checking Perl (needed for SQLCipher build)"

if (Test-Command 'perl') {
    Write-Skip "Perl ($(perl -e 'print $^V'))"
} else {
    Write-Host "  Installing Strawberry Perl..." -ForegroundColor Yellow
    if ($hasWinget) {
        winget install --id StrawberryPerl.StrawberryPerl --accept-package-agreements --accept-source-agreements --silent
    } else {
        Write-Fail "Please install Strawberry Perl from https://strawberryperl.com/"
        Pop-Location; exit 1
    }
    $env:Path = [System.Environment]::GetEnvironmentVariable('Path', 'Machine') + ';' +
                [System.Environment]::GetEnvironmentVariable('Path', 'User')
    Write-Ok "Strawberry Perl installed"
}

# ── 6. Visual Studio Build Tools ────────────────────────────────────────────

Write-Step "Checking C/C++ compiler (MSVC)"

$hasVS = $false
$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
if (Test-Path $vswhere) {
    $vsPath = & $vswhere -latest -property installationPath 2>$null
    if ($vsPath) { $hasVS = $true }
}

if ($hasVS) {
    Write-Skip "Visual Studio / Build Tools found at $vsPath"
} else {
    Write-Host "  Installing Visual Studio Build Tools 2022 (C++ workload)..." -ForegroundColor Yellow
    if ($hasWinget) {
        winget install --id Microsoft.VisualStudio.2022.BuildTools `
            --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended" `
            --accept-package-agreements --accept-source-agreements
    } else {
        Write-Warn "Please install Visual Studio Build Tools 2022 with C++ workload."
        Write-Warn "Download: https://visualstudio.microsoft.com/visual-cpp-build-tools/"
    }
    Write-Ok "Build Tools installed (you may need to restart your terminal)"
}

# ── 7. Python packages ──────────────────────────────────────────────────────

Write-Step "Installing Python packages (fpdf2, markdown)"

& $pythonCmd -m pip install --quiet --upgrade pip 2>&1 | Out-Null
& $pythonCmd -m pip install --quiet fpdf2 markdown 2>&1 | Out-Null
Write-Ok "Python packages installed"

# ── 8. npm dependencies ─────────────────────────────────────────────────────

Write-Step "Installing npm dependencies"

if (Test-Path "$projectRoot\node_modules") {
    Write-Skip "node_modules already exists (run 'npm ci' manually to refresh)"
} else {
    npm ci 2>&1 | Out-Null
    Write-Ok "npm dependencies installed"
}

# ── 9. Health check ─────────────────────────────────────────────────────────

Write-Step "Running health check"

$allOk = $true
$checks = @(
    @{ Name = 'Python';  Cmd = { & $pythonCmd --version 2>&1 } },
    @{ Name = 'Git';     Cmd = { git --version 2>&1 } },
    @{ Name = 'Node.js'; Cmd = { node --version 2>&1 } },
    @{ Name = 'npm';     Cmd = { npm --version 2>&1 } },
    @{ Name = 'Rust';    Cmd = { rustc --version 2>&1 } },
    @{ Name = 'Cargo';   Cmd = { cargo --version 2>&1 } },
    @{ Name = 'Perl';    Cmd = { perl -e "print qq{perl $^V}" 2>&1 } }
)

foreach ($check in $checks) {
    try {
        $result = & $check.Cmd
        Write-Host "  $($check.Name): $result" -ForegroundColor Green
    } catch {
        Write-Host "  $($check.Name): NOT FOUND" -ForegroundColor Red
        $allOk = $false
    }
}

Write-Host ""
Write-Host "=============================================" -ForegroundColor Cyan
if ($allOk) {
    Write-Host "  Setup complete!" -ForegroundColor Green
    Write-Host ""
    Write-Host "  Next steps:" -ForegroundColor White
    Write-Host "    1. Run email sync:    $pythonCmd scripts\sync_gmail.py" -ForegroundColor White
    Write-Host "    2. Build desktop app: npm run build" -ForegroundColor White
    Write-Host "    3. Run desktop dev:   npm run dev" -ForegroundColor White
} else {
    Write-Host "  Setup completed with warnings." -ForegroundColor Yellow
    Write-Host "  Some tools may need manual installation." -ForegroundColor Yellow
    Write-Host "  Close and reopen your terminal, then re-run this script." -ForegroundColor Yellow
}
Write-Host "=============================================" -ForegroundColor Cyan
Write-Host ""

Pop-Location
