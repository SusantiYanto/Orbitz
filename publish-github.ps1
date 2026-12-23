# Orbitz v0.1.0 One-Click GitHub Auto-Publisher (SusantiYanto/Orbitz)
# Runs clippy + tests + Windows release build + local ZIP packaging, initializes/commits
# an isolated git repo inside Orbitz/, pushes main + v0.1.0 annotated tag (triggering
# GitHub Actions 3-OS Release for Windows, macOS ARM64/x64 & Linux + GitHub Pages deploy),
# updates repo About/Homepage/Topics, enables GitHub Pages, and creates Release v0.1.0!
$ErrorActionPreference = 'Stop'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8

try {
  $ExpectedOwner = "SusantiYanto"
  $RepoName      = "Orbitz"
  $TagName       = "v0.1.0"
  $TagMessage    = "Orbitz v0.1.0 - Ultra-Lightweight Pure Rust Anime-Tactical Radial Quick-Menu for Windows, macOS & Linux."
  $ReleaseTitle  = "Orbitz v0.1.0 - Anime-Tactical Radial Quick-Menu (Windows, macOS & Linux)"
  $RepoDesc      = "Flick to launch anything in a single gesture - ultra-lightweight Pure Rust anime-tactical radial quick-menu for apps, websites & shortcuts (0.60 MB idle RAM, 1.76 MB binary, 7 bespoke themes) for Windows, macOS & Linux."
  $HomepageUrl   = "https://susantiyanto.github.io/Orbitz/"
  $Topics        = @("rust", "radial-menu", "launcher", "anime-ui", "windows", "linux", "macos", "desktop-app", "productivity", "lightweight")

  $RootDir    = Split-Path -Parent $MyInvocation.MyCommand.Path
  $ReleaseDir = Join-Path $RootDir "release"
  $NotesPath  = Join-Path $RootDir "docs\RELEASE_NOTES.md"

  Set-Location $RootDir

  Write-Host ""
  Write-Host "================================================================" -ForegroundColor White
  Write-Host "   ORBITZ v0.1.0 - GITHUB UPLOADER ($ExpectedOwner/$RepoName)" -ForegroundColor White
  Write-Host "================================================================" -ForegroundColor White
  Write-Host ""

  # 0. Verify code, build Windows release binary, and package local Windows ZIP + SHA256SUMS
  Write-Host "[0/6] Running clippy, unit tests, release build & Windows package..." -ForegroundColor Cyan
  Get-Process orbitz -ErrorAction SilentlyContinue | Stop-Process -Force
  cargo clippy --workspace --all-targets -- -D warnings
  if ($LASTEXITCODE -ne 0) { throw "cargo clippy failed." }
  cargo test --workspace
  if ($LASTEXITCODE -ne 0) { throw "cargo test failed." }
  cargo build --release
  if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed." }

  $WinExe = Join-Path $RootDir "target\release\orbitz.exe"
  if (-not (Test-Path $WinExe)) { throw "Missing release binary: $WinExe" }

  # Refresh docs/images editorial showcase assets so README & GitHub Pages are always up to date
  Start-Process -FilePath $WinExe -ArgumentList "export-showcase","docs/images" -Wait

  if (Test-Path $ReleaseDir) { Remove-Item $ReleaseDir -Recurse -Force }
  $StageDir = Join-Path $ReleaseDir "stage"
  New-Item -ItemType Directory -Force -Path $StageDir | Out-Null
  Copy-Item $WinExe (Join-Path $StageDir "orbitz.exe")
  Copy-Item (Join-Path $RootDir "README.md") (Join-Path $StageDir "README.md")
  Copy-Item (Join-Path $RootDir "LICENSE") (Join-Path $StageDir "LICENSE")

  $WinZipName = "orbitz-windows-x86_64-$TagName.zip"
  $WinZipPath = Join-Path $ReleaseDir $WinZipName
  Compress-Archive -Path "$StageDir\*" -DestinationPath $WinZipPath -Force
  Remove-Item $StageDir -Recurse -Force

  $WinHash = (Get-FileHash -Path $WinZipPath -Algorithm SHA256).Hash.ToLowerInvariant()
  "$WinHash  $WinZipName" | Set-Content -Path (Join-Path $ReleaseDir "SHA256SUMS.txt") -Encoding UTF8

  # Ensure isolated local git repo inside Orbitz folder
  if (-not (Test-Path (Join-Path $RootDir ".git"))) {
    git init -b main
    git config user.name $ExpectedOwner
    git config user.email "$ExpectedOwner@users.noreply.github.com"
    git add .
    git commit -m "Release Orbitz $TagName - Anime-Tactical Radial Quick-Menu (Windows, macOS & Linux)"
  } else {
    git config user.name $ExpectedOwner
    git config user.email "$ExpectedOwner@users.noreply.github.com"
    git add .
    $status = git status --porcelain
    if ($status) {
      git commit -m "Release Orbitz $TagName"
    }
  }
  git tag -f -a $TagName -m $TagMessage

  # Detect GitHub Token from env or clipboard
  $Token = $env:GITHUB_TOKEN
  if ([string]::IsNullOrWhiteSpace($Token)) {
    try {
      $clip = (Get-Clipboard -Raw).Trim()
      if ($clip -match '^(ghp_|github_pat_)[A-Za-z0-9_]+$') {
        $Token = $clip
        Write-Host "[OK] GitHub Token detected automatically from Clipboard!" -ForegroundColor Green
      }
    } catch {}
  }

  $bravePaths = @(
    "$env:ProgramFiles\BraveSoftware\Brave-Browser\Application\brave.exe",
    "${env:ProgramFiles(x86)}\BraveSoftware\Brave-Browser\Application\brave.exe",
    "$env:LOCALAPPDATA\BraveSoftware\Brave-Browser\Application\brave.exe"
  )
  $braveExe = $bravePaths | Where-Object { Test-Path $_ } | Select-Object -First 1

  if ([string]::IsNullOrWhiteSpace($Token)) {
    $TokenUrl = "https://github.com/settings/tokens/new?description=Orbitz-$TagName-Uploader&scopes=repo,workflow"
    if ($braveExe) { Start-Process -FilePath $braveExe -ArgumentList $TokenUrl } else { Start-Process $TokenUrl }
    $Token = (Read-Host "Paste GitHub Token for $ExpectedOwner (ghp_... / github_pat_...) then press ENTER").Trim()
  }

  if ([string]::IsNullOrWhiteSpace($Token)) { throw "Token is empty." }

  $Headers = @{
    "Authorization"        = "Bearer $Token"
    "Accept"               = "application/vnd.github+json"
    "X-GitHub-Api-Version" = "2022-11-28"
    "User-Agent"           = "Orbitz-Publisher"
  }

  Write-Host "`n[1/6] Verifying GitHub account..." -ForegroundColor Cyan
  $Me = Invoke-RestMethod -Method Get -Uri "https://api.github.com/user" -Headers $Headers
  $Owner = $Me.login
  Write-Host "      Signed in as: $Owner" -ForegroundColor Green

  Write-Host "[2/6] Checking repository $ExpectedOwner/$RepoName..." -ForegroundColor Cyan
  $repoExists = $false
  try {
    $null = Invoke-RestMethod -Method Get -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName" -Headers $Headers
    $repoExists = $true
  } catch {}
  if (-not $repoExists) {
    $CreatePayload = @{
      name        = $RepoName
      description = $RepoDesc
      homepage    = $HomepageUrl
      private     = $false
      auto_init   = $false
    } | ConvertTo-Json -Compress
    $null = Invoke-RestMethod -Method Post -Uri "https://api.github.com/user/repos" -Headers $Headers -Body ([System.Text.Encoding]::UTF8.GetBytes($CreatePayload)) -ContentType "application/json; charset=utf-8"
    Write-Host "      Created new repository $ExpectedOwner/$RepoName!" -ForegroundColor Green
  } else {
    Write-Host "      Repository $ExpectedOwner/$RepoName found." -ForegroundColor Green
  }

  Write-Host "[3/6] Pushing clean source code (main) & $TagName tag..." -ForegroundColor Cyan
  $remoteUrl = "https://github.com/$ExpectedOwner/$RepoName.git"
  $existingRemote = git remote 2>$null
  if ($existingRemote -contains "origin") { git remote set-url origin $remoteUrl } else { git remote add origin $remoteUrl }
  $BasicAuth = [Convert]::ToBase64String([Text.Encoding]::ASCII.GetBytes("${Owner}:${Token}"))
  git -c "credential.helper=" -c "http.https://github.com/.extraheader=AUTHORIZATION: basic $BasicAuth" push -u origin main --force
  if ($LASTEXITCODE -ne 0) { throw "git push origin main failed." }
  git -c "credential.helper=" -c "http.https://github.com/.extraheader=AUTHORIZATION: basic $BasicAuth" push origin $TagName --force
  if ($LASTEXITCODE -ne 0) { throw "git push origin $TagName failed." }
  Write-Host "      Source code, README, GitHub Pages site, 3-OS workflows & tag $TagName pushed!" -ForegroundColor Green

  Write-Host "[4/6] Updating repository About description, website & topics..." -ForegroundColor Cyan
  $RepoPayload = @{
    name         = $RepoName
    description  = $RepoDesc
    homepage     = $HomepageUrl
    private      = $false
    has_issues   = $true
    has_projects = $false
    has_wiki     = $false
  } | ConvertTo-Json -Compress
  $null = Invoke-RestMethod -Method Patch -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName" -Headers $Headers -Body ([System.Text.Encoding]::UTF8.GetBytes($RepoPayload)) -ContentType "application/json; charset=utf-8"
  $TopicsPayload = @{ names = $Topics } | ConvertTo-Json -Compress
  $null = Invoke-RestMethod -Method Put -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName/topics" -Headers $Headers -Body ([System.Text.Encoding]::UTF8.GetBytes($TopicsPayload)) -ContentType "application/json; charset=utf-8"
  Write-Host "      About, website, and topics updated!" -ForegroundColor Green

  Write-Host "[5/6] Enabling GitHub Pages (GitHub Actions workflow)..." -ForegroundColor Cyan
  $PagesPayload = @{ build_type = "workflow" } | ConvertTo-Json -Compress
  try {
    $null = Invoke-RestMethod -Method Post -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName/pages" -Headers $Headers -Body ([System.Text.Encoding]::UTF8.GetBytes($PagesPayload)) -ContentType "application/json; charset=utf-8"
    Write-Host "      GitHub Pages enabled -> $HomepageUrl" -ForegroundColor Green
  } catch {
    try {
      $null = Invoke-RestMethod -Method Put -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName/pages" -Headers $Headers -Body ([System.Text.Encoding]::UTF8.GetBytes($PagesPayload)) -ContentType "application/json; charset=utf-8"
      Write-Host "      GitHub Pages configured -> $HomepageUrl" -ForegroundColor Green
    } catch {
      Write-Host "      (Pages will activate automatically via pages.yml workflow)" -ForegroundColor Yellow
    }
  }
  # Trigger pages.yml workflow dispatch right after enabling Pages so first-time publish goes live immediately!
  try {
    $DispatchPayload = @{ ref = "main" } | ConvertTo-Json -Compress
    $null = Invoke-RestMethod -Method Post -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName/actions/workflows/pages.yml/dispatches" -Headers $Headers -Body ([System.Text.Encoding]::UTF8.GetBytes($DispatchPayload)) -ContentType "application/json; charset=utf-8"
    Write-Host "      Triggered GitHub Pages deployment workflow!" -ForegroundColor Green
  } catch {}

  Write-Host "[6/6] Publishing Release $TagName & attaching Windows build (GitHub Actions builds Linux + macOS automatically)..." -ForegroundColor Cyan
  $ReleaseBody = [System.IO.File]::ReadAllText($NotesPath, [System.Text.Encoding]::UTF8)
  $ReleaseObj = $null
  try {
    $ReleaseObj = Invoke-RestMethod -Method Get -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName/releases/tags/$TagName" -Headers $Headers
  } catch {}

  $RelPayload = @{
    tag_name    = $TagName
    name        = $ReleaseTitle
    body        = $ReleaseBody
    draft       = $false
    prerelease  = $false
    make_latest = "true"
  } | ConvertTo-Json -Compress

  if ($null -eq $ReleaseObj) {
    $ReleaseObj = Invoke-RestMethod -Method Post -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName/releases" -Headers $Headers -Body ([System.Text.Encoding]::UTF8.GetBytes($RelPayload)) -ContentType "application/json; charset=utf-8"
  } else {
    $ReleaseObj = Invoke-RestMethod -Method Patch -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName/releases/$($ReleaseObj.id)" -Headers $Headers -Body ([System.Text.Encoding]::UTF8.GetBytes($RelPayload)) -ContentType "application/json; charset=utf-8"
  }

  $UploadBase = ($ReleaseObj.upload_url -replace '\{\?name,label\}$', '')
  $ExistingAssets = @()
  try {
    $ExistingAssets = Invoke-RestMethod -Method Get -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName/releases/$($ReleaseObj.id)/assets" -Headers $Headers
  } catch {}

  foreach ($assetName in @($WinZipName, "SHA256SUMS.txt")) {
    $old = $ExistingAssets | Where-Object { $_.name -eq $assetName }
    if ($old) {
      Invoke-RestMethod -Method Delete -Uri "https://api.github.com/repos/$ExpectedOwner/$RepoName/releases/assets/$($old.id)" -Headers $Headers
    }
    $assetPath = Join-Path $ReleaseDir $assetName
    $bytes = [System.IO.File]::ReadAllBytes($assetPath)
    $ctype = if ($assetName.EndsWith(".zip")) { "application/zip" } else { "text/plain; charset=utf-8" }
    $uploadUri = "${UploadBase}?name=$([Uri]::EscapeDataString($assetName))"
    $null = Invoke-RestMethod -Method Post -Uri $uploadUri -Headers $Headers -Body $bytes -ContentType $ctype
    Write-Host "      Uploaded: $assetName" -ForegroundColor Green
  }

  Write-Host ""
  Write-Host "================================================================" -ForegroundColor Green
  Write-Host "   DONE 100%! ORBITZ $TagName IS LIVE ON GITHUB!" -ForegroundColor Green
  Write-Host "   Repo:    https://github.com/$ExpectedOwner/$RepoName" -ForegroundColor Cyan
  Write-Host "   Site:    $HomepageUrl" -ForegroundColor Cyan
  Write-Host "   Release: https://github.com/$ExpectedOwner/$RepoName/releases/tag/$TagName" -ForegroundColor Cyan
  Write-Host "   3-OS CI: https://github.com/$ExpectedOwner/$RepoName/actions" -ForegroundColor Yellow
  Write-Host "   (GitHub Actions is now building Linux + macOS ARM64/Intel" -ForegroundColor Yellow
  Write-Host "    and will attach them + SHA256SUMS.txt to Release $TagName!)" -ForegroundColor Yellow
  Write-Host "================================================================" -ForegroundColor Green

  $OpenRepo    = "https://github.com/$ExpectedOwner/$RepoName"
  $OpenActions = "https://github.com/$ExpectedOwner/$RepoName/actions"
  $OpenRel     = "https://github.com/$ExpectedOwner/$RepoName/releases/tag/$TagName"
  if ($braveExe) {
    Start-Process -FilePath $braveExe -ArgumentList $OpenRepo
    Start-Process -FilePath $braveExe -ArgumentList $OpenActions
    Start-Process -FilePath $braveExe -ArgumentList $OpenRel
  } else {
    Start-Process $OpenRepo
    Start-Process $OpenActions
    Start-Process $OpenRel
  }
} catch {
  Write-Host "`n[ERROR] $($_.Exception.Message)" -ForegroundColor Red
  if ($_.ErrorDetails) { Write-Host $_.ErrorDetails.Message -ForegroundColor Yellow }
}
Read-Host "`nPress ENTER to close this window"
