<#
  안도미 로컬 테스트 설치/제거 스크립트 (architecture.md §8.4 B)

  설치: 이 파일을 오른쪽 클릭 > "PowerShell에서 실행"
        또는  powershell -ExecutionPolicy Bypass -File .\install.ps1
  제거: 같은 폴더의 uninstall.cmd 더블클릭
        또는  powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall
        앱을 지운 뒤 테스트 인증서도 지울지 묻습니다.
        묻지 않고 함께 지우려면 -RemoveCertificate 를 붙입니다.
  -Yes: 질문 없이 실행합니다(자동화용). 다른 안도미 테스트 앱이 남아 있으면 인증서는 지우지 않습니다.

  관리자 권한은 "로컬 컴퓨터 > 신뢰할 수 있는 사람"에 테스트 인증서를 등록하거나 지울 때만
  필요합니다(UAC 확인 창). 앱 설치와 제거에는 필요 없습니다.
#>
param(
  [switch] $Uninstall,
  [switch] $RemoveCertificate,
  [switch] $Yes
)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$store = "Cert:\LocalMachine\TrustedPeople"
$subject = "CN=Andomi Test"

function Finish([int] $code) {
  if (-not $Yes) {
    # Read-Host can omit its prompt when standard input is redirected.
    Write-Host "Enter를 누르면 닫힙니다"
    Read-Host | Out-Null
  }
  exit $code
}
# 10 tells uninstall.cmd that the message has been shown and confirmed.
function Fail([string] $message) { Write-Host $message -ForegroundColor Red; Finish 10 }
# Anything unexpected: show the reason and keep the window open.
trap { Fail "오류가 나서 멈췄습니다: $($_.Exception.Message)`n이 창을 캡처해서 담당자에게 보내 주세요." }
function Confirm-Yes([string] $question) { (Read-Host "$question (y/N)") -match '^\s*[yY]' }
function Test-Trusted([string] $thumbprint) { Test-Path (Join-Path $store $thumbprint) }

# Runs one command elevated. Only the certificate store needs it.
function Invoke-Elevated([string] $command) {
  $encoded = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($command))
  try {
    Start-Process powershell.exe -Verb RunAs -Wait -WindowStyle Hidden -ArgumentList "-NoProfile", "-ExecutionPolicy", "Bypass", "-EncodedCommand", $encoded
    return $true
  } catch { return $false }
}

$msix = Get-ChildItem -LiteralPath $here -Filter *.msix | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $msix) { Fail ".msix 파일을 찾지 못했습니다. zip을 모두 압축 푼 폴더에서 실행해 주세요." }

# Package identity name, from the manifest inside the .msix (a zip file).
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($msix.FullName)
try {
  $reader = New-Object System.IO.StreamReader($zip.GetEntry("AppxManifest.xml").Open())
  [xml] $manifest = $reader.ReadToEnd()
  $reader.Close()
} finally { $zip.Dispose() }
$identity = $manifest.Package.Identity.Name

# Only ever touch the certificate that signed this package.
$cerPath = Join-Path $here "AndomiTest.cer"
if (-not (Test-Path -LiteralPath $cerPath)) { Fail "AndomiTest.cer 파일을 찾지 못했습니다." }
$cert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2 $cerPath
$signer = (Get-AuthenticodeSignature -LiteralPath $msix.FullName).SignerCertificate
if ($cert.Subject -ne $subject -or -not $signer -or $signer.Thumbprint -ne $cert.Thumbprint) {
  Fail "AndomiTest.cer가 이 앱의 서명 인증서와 다릅니다. 파일을 다시 내려받아 주세요."
}
$thumb = $cert.Thumbprint

if ($Uninstall) {
  $pkg = Get-AppxPackage -Name $identity
  if ($pkg) {
    Remove-AppxPackage -Package $pkg.PackageFullName
    Write-Host "앱을 제거했습니다: $identity" -ForegroundColor Green
  } else { Write-Host "앱이 설치돼 있지 않습니다: $identity" }

  if (-not (Test-Trusted $thumb)) {
    Write-Host "테스트 인증서는 등록돼 있지 않습니다."
    Finish 0
  }
  $others = @(Get-AppxPackage | Where-Object { $_.Publisher -eq $subject })
  if ($others) {
    Write-Host "주의: 같은 인증서를 쓰는 안도미 테스트 앱이 남아 있습니다." -ForegroundColor Yellow
    $others | ForEach-Object { Write-Host "  - $($_.Name) $($_.Version)" -ForegroundColor Yellow }
    Write-Host "인증서를 지우면 이 앱들을 업데이트하거나 다시 설치할 때 인증서를 새로 등록해야 합니다." -ForegroundColor Yellow
  }
  if ($Yes) { $remove = $RemoveCertificate -and -not $others }
  elseif ($RemoveCertificate -and -not $others) { $remove = $true }
  else { $remove = Confirm-Yes "테스트 인증서도 지울까요? 안도미 시험을 모두 마쳤다면 y를 권장합니다." }

  if ($remove) {
    Write-Host "관리자 확인 창이 뜨면 [예]를 눌러 주세요." -ForegroundColor Cyan
    $ran = Invoke-Elevated "Remove-Item -LiteralPath '$store\$thumb'"
    if (-not $ran -or (Test-Trusted $thumb)) { Fail "인증서를 지우지 못했습니다. 체크리스트의 '인증서 직접 지우기'를 따라 주세요." }
    Write-Host "테스트 인증서를 지웠습니다." -ForegroundColor Green
  } else { Write-Host "테스트 인증서는 남겨 두었습니다." }
  Finish 0
}

if (Test-Trusted $thumb) {
  Write-Host "[1/2] 테스트 인증서가 이미 등록돼 있습니다." -ForegroundColor Cyan
} else {
  Write-Host "[1/2] 테스트 인증서를 등록합니다. 관리자 확인 창에서 [예]를 눌러 주세요." -ForegroundColor Cyan
  $quoted = $cerPath.Replace("'", "''")
  $ran = Invoke-Elevated "Import-Certificate -FilePath '$quoted' -CertStoreLocation $store"
  if (-not $ran -or -not (Test-Trusted $thumb)) { Fail "인증서를 등록하지 못했습니다. 체크리스트 1-A(인증서 수동 등록)를 따라 주세요." }
}

Write-Host "[2/2] $($msix.Name) 설치 중..." -ForegroundColor Cyan
try { Add-AppxPackage -Path $msix.FullName -ForceUpdateFromAnyVersion }
catch { Fail "설치 실패: $($_.Exception.Message)" }
$pkg = Get-AppxPackage -Name $identity
Write-Host "설치했습니다: $($pkg.Name) $($pkg.Version)" -ForegroundColor Green
Write-Host "시작 메뉴에서 실행하세요. 시험이 끝나면 uninstall.cmd로 앱과 인증서를 지울 수 있습니다."
Finish 0
