# 下载、校验并提取固定版本的官方 Tailscale sidecar（Windows）。
# 选择 MSI 官方发布源的原因：Tailscale 在 Windows 上只发布 MSI/EXE，没有独立 zip；
# MSI 可用 msiexec /a 管理解包提取 tailscale.exe 与 tailscaled.exe，不安装、不写系统目录、不触发 UAC。
# 二进制不提交仓库；cargo test 不依赖 sidecar，发布时先运行本脚本再带 tauri.sidecar.conf.json 打包。
param(
    [string]$Version = "1.106.6",
    [string]$Sha256 = "9b7bef47bc3b6eb717118fc591413321eb0737c59b801c5347ec71dd25cab38b",
    [string]$TargetTriple = "x86_64-pc-windows-msvc",
    [string]$ExpectedSignerThumbprint = "108F172FDE945B21A5C0696731D6220D67D1C39E"
)

$ErrorActionPreference = "Stop"

if ($TargetTriple -ne "x86_64-pc-windows-msvc") {
    throw "本脚本只下载 amd64 MSI，仅支持 x86_64-pc-windows-msvc（收到 $TargetTriple）。"
}

if ($Version -ne "1.106.6") {
    throw "本脚本固定版本为 1.106.6；升级 Tailscale 时必须同时更新官方包 URL、SHA-256、许可与第三方组件清单。"
}

$root = Split-Path -Parent $PSScriptRoot
$outDir = Join-Path $root "binaries"
$cacheDir = Join-Path $outDir ".cache"
$msi = Join-Path $cacheDir "tailscale-setup-$Version-amd64.msi"
$extractDir = Join-Path $cacheDir "extract-$Version"
$url = "https://pkgs.tailscale.com/stable/tailscale-setup-$Version-amd64.msi"

New-Item -ItemType Directory -Force -Path $outDir, $cacheDir | Out-Null

if (-not (Test-Path $msi)) {
    Write-Host "Downloading $url"
    Invoke-WebRequest -Uri $url -OutFile $msi -UseBasicParsing
}

$actual = (Get-FileHash -Algorithm SHA256 -Path $msi).Hash.ToLowerInvariant()
if ($actual -ne $Sha256.ToLowerInvariant()) {
    Remove-Item -Force $msi -ErrorAction SilentlyContinue
    throw "SHA-256 mismatch for $url`: expected $Sha256, got $actual"
}

function Assert-TailscaleSignature([string]$Path) {
    $info = Get-AuthenticodeSignature -FilePath $Path
    if ($info.Status -ne "Valid") {
        throw "Tailscale signature invalid: path=$Path status=$($info.Status)"
    }
    $thumb = $info.SignerCertificate.Thumbprint.ToUpperInvariant()
    if ($thumb -ne $ExpectedSignerThumbprint.ToUpperInvariant()) {
        throw "Tailscale signer thumbprint mismatch: path=$Path thumbprint=$thumb"
    }
}

Assert-TailscaleSignature $msi

if (Test-Path $extractDir) {
    Remove-Item -Recurse -Force $extractDir
}
New-Item -ItemType Directory -Force -Path $extractDir | Out-Null
Write-Host "Extracting MSI (administrative image, no install)..."
$proc = Start-Process -FilePath "msiexec.exe" -ArgumentList @("/a", "`"$msi`"", "/qn", "TARGETDIR=`"$extractDir`"") -PassThru -Wait
if ($proc.ExitCode -ne 0) {
    throw "msiexec /a failed with exit code $($proc.ExitCode)"
}

$cli = Get-ChildItem -Path $extractDir -Recurse -Filter "tailscale.exe" | Select-Object -First 1
$daemon = Get-ChildItem -Path $extractDir -Recurse -Filter "tailscaled.exe" | Select-Object -First 1
if (-not $cli -or -not $daemon) {
    throw "tailscale.exe / tailscaled.exe not found in extracted MSI"
}

foreach ($item in @(@($cli, "tailscale"), @($daemon, "tailscaled"))) {
    $src = $item[0].FullName
    Assert-TailscaleSignature $src
    $dst = Join-Path $outDir ("{0}-{1}.exe" -f $item[1], $TargetTriple)
    $tmp = "$dst.tmp"
    Remove-Item -Force $tmp -ErrorAction SilentlyContinue
    try {
        Copy-Item -Force -Path $src -Destination $tmp
        Assert-TailscaleSignature $tmp
        Move-Item -Force -Path $tmp -Destination $dst
    } catch {
        Remove-Item -Force $tmp -ErrorAction SilentlyContinue
        throw
    }
    Write-Host "Prepared $dst"
}

Write-Host "Tailscale $Version sidecar ready in $outDir"
