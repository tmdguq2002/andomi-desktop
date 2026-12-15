<#
  안도미 로컬 테스트 설치 스크립트 (architecture.md §8.4 B)

  사용법: 이 파일을 오른쪽 클릭 > "PowerShell에서 실행"
          또는 PowerShell에서  powershell -ExecutionPolicy Bypass -File .\install.ps1
  제거:   powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall

  1) 같은 폴더의 .cer 테스트 인증서를 "로컬 컴퓨터 > 신뢰할 수 있는 사람"에 등록합니다.
     이 단계만 관리자 권한이 필요해서 UAC 확인 창이 한 번 뜹니다(이미 등록돼 있으면 건너뜁니다).
  2) 같은 폴더의 .msix를 현재 사용자에게 설치합니다(관리자 권한 불필요).
#>
param([switch] $Uninstall)
$ErrorActionPreference = "Stop"
$here = Split-Path -Parent $MyInvocation.MyCommand.Path

$msix = Get-ChildItem -Path $here -Filter *.msix | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$cer  = Get-ChildItem -Path $here -Filter *.cer  | Select-Object -First 1
if (-not $msix) { Write-Host ".msix 파일을 찾지 못했습니다. zip을 모두 압축 푼 폴더에서 실행해 주세요." -ForegroundColor Red; Read-Host "Enter를 누르면 닫힙니다"; exit 1 }

# Read the package identity name from the manifest inside the .msix (a zip file).
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($msix.FullName)
try {
  $entry = $zip.GetEntry("AppxManifest.xml")
  $reader = New-Object System.IO.StreamReader($entry.Open())
  [xml]$manifest = $reader.ReadToEnd()
  $reader.Close()
} finally { $zip.Dispose() }
$identity = $manifest.Package.Identity.Name

if ($Uninstall) {
  $pkg = Get-AppxPackage -Name $identity
  if ($pkg) { Remove-AppxPackage -Package $pkg.PackageFullName; Write-Host "제거했습니다: $($pkg.Name)" -ForegroundColor Green }
  else { Write-Host "설치돼 있지 않습니다: $identity" }
  Read-Host "Enter를 누르면 닫힙니다"; exit 0
}

if ($cer) {
  $cert = New-Object System.Security.Cryptography.X509Certificates.X509Certificate2 $cer.FullName
  $trusted = Get-ChildItem Cert:\LocalMachine\TrustedPeople | Where-Object Thumbprint -eq $cert.Thumbprint
  if (-not $trusted) {
    Write-Host "[1/2] 테스트 인증서를 등록합니다. 관리자 확인 창에서 [예]를 눌러 주세요." -ForegroundColor Cyan
    $cmd = "Import-Certificate -FilePath '$($cer.FullName)' -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null"
    try {
      $p = Start-Process powershell.exe -Verb RunAs -Wait -PassThru -ArgumentList @("-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", $cmd)
    } catch {
      Write-Host "관리자 권한을 얻지 못했습니다. 체크리스트 1-A(인증서 수동 등록)를 따라 주세요." -ForegroundColor Red
      Read-Host "Enter를 누르면 닫힙니다"; exit 1
    }
    $trusted = Get-ChildItem Cert:\LocalMachine\TrustedPeople | Where-Object Thumbprint -eq $cert.Thumbprint
    if (-not $trusted) { Write-Host "인증서 등록이 확인되지 않습니다." -ForegroundColor Red; Read-Host "Enter를 누르면 닫힙니다"; exit 1 }
  } else {
    Write-Host "[1/2] 테스트 인증서가 이미 등록돼 있습니다." -ForegroundColor Cyan
  }
}

Write-Host "[2/2] $($msix.Name) 설치 중..." -ForegroundColor Cyan
try {
  Add-AppxPackage -Path $msix.FullName -ForceUpdateFromAnyVersion
} catch {
  Write-Host "설치 실패: $($_.Exception.Message)" -ForegroundColor Red
  Read-Host "Enter를 누르면 닫힙니다"; exit 1
}
$pkg = Get-AppxPackage -Name $identity
Write-Host "설치했습니다: $($pkg.Name) $($pkg.Version)" -ForegroundColor Green
Write-Host "시작 메뉴에서 실행하세요."
Read-Host "Enter를 누르면 닫힙니다"
