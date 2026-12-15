<#
.SYNOPSIS
  Builds an MSIX layout folder: executable + logos + AppxManifest.xml from the template.
  architecture.md §12 (windows-build.yml), S6. Used for both the product and the spike.
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory)] [string] $Exe,
  [Parameter(Mandatory)] [string] $OutDir,
  [Parameter(Mandatory)] [string] $Version,          # Major.Minor.Build.0
  [Parameter(Mandatory)] [string] $IdentityName,
  [Parameter(Mandatory)] [string] $AppId,
  [Parameter(Mandatory)] [string] $DisplayName,
  [string] $Description = "안양도시공사 안도미 데스크톱 도우미",
  [string] $Publisher = "CN=Andomi Test",
  [string] $PublisherDisplayName = "Anyang Urban Corporation",
  [string] $Template = (Join-Path $PSScriptRoot "..\msix\AppxManifest.local-test.xml.tmpl"),
  [string] $AssetsDir = (Join-Path $PSScriptRoot "..\msix\Assets"),
  [string[]] $Extra = @()
)
$ErrorActionPreference = "Stop"

if ($Version -notmatch '^\d+\.\d+\.\d+\.0$') { throw "Version must be Major.Minor.Build.0, got '$Version'" }
if (-not (Test-Path $Exe)) { throw "Executable not found: $Exe" }

if (Test-Path $OutDir) { Remove-Item -Recurse -Force $OutDir }
New-Item -ItemType Directory -Force -Path (Join-Path $OutDir "Assets") | Out-Null

Copy-Item $Exe $OutDir
foreach ($f in $Extra) { Copy-Item $f $OutDir }
Copy-Item (Join-Path $AssetsDir "*.png") (Join-Path $OutDir "Assets")

function Escape-Xml([string] $s) { [System.Security.SecurityElement]::Escape($s) }

$tokens = @{
  "IDENTITY_NAME"          = $IdentityName
  "PUBLISHER"              = $Publisher
  "VERSION"                = $Version
  "DISPLAY_NAME"           = $DisplayName
  "PUBLISHER_DISPLAY_NAME" = $PublisherDisplayName
  "APP_ID"                 = $AppId
  "EXECUTABLE"             = (Split-Path $Exe -Leaf)
  "DESCRIPTION"            = $Description
}
$xml = Get-Content -Raw -Encoding UTF8 $Template
foreach ($k in $tokens.Keys) { $xml = $xml.Replace("{{$k}}", (Escape-Xml $tokens[$k])) }
if ($xml -match '\{\{[A-Z_]+\}\}') { throw "Unfilled token in manifest: $($Matches[0])" }
[xml]$null = $xml   # well-formedness check
[System.IO.File]::WriteAllText((Join-Path $OutDir "AppxManifest.xml"), $xml, (New-Object System.Text.UTF8Encoding $false))

Get-ChildItem -Recurse $OutDir | ForEach-Object { Write-Host "  layout: $($_.FullName.Substring((Resolve-Path $OutDir).Path.Length))" }
