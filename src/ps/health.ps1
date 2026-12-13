$since = (Get-Date).AddDays(-30)
function cnt($f) { try { @(Get-WinEvent -FilterHashtable $f -MaxEvents 1000 -ErrorAction Stop).Count } catch { 0 } }
function last($f) { try { $e = Get-WinEvent -FilterHashtable $f -MaxEvents 1 -ErrorAction Stop; $e.TimeCreated.ToString('yyyy-MM-dd HH:mm') } catch { $null } }
$whea = @{LogName='System'; ProviderName='Microsoft-Windows-WHEA-Logger'; StartTime=$since}
$bsod = @{LogName='System'; ProviderName='Microsoft-Windows-WER-SystemErrorReporting'; Id=1001; StartTime=$since}
$kp41 = @{LogName='System'; ProviderName='Microsoft-Windows-Kernel-Power'; Id=41; StartTime=$since}
$disk = @{LogName='System'; ProviderName='disk'; Id=7,11,51,153; StartTime=$since}
$appc = @{LogName='Application'; ProviderName='Application Error'; Id=1000; StartTime=$since}
$drv = @(Get-CimInstance Win32_PnPEntity | Where-Object { $_.ConfigManagerErrorCode -ne 0 } | ForEach-Object { [pscustomobject]@{ name= if($_.Name){$_.Name}else{$_.PNPDeviceID}; code=$_.ConfigManagerErrorCode } })
$mp = Get-MpComputerStatus -ErrorAction SilentlyContinue
$pending = (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending') -or (Test-Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired')
$startup = @(Get-CimInstance Win32_StartupCommand).Count
$lic = Get-CimInstance SoftwareLicensingProduct -Filter "PartialProductKey IS NOT NULL AND Name LIKE 'Windows%'" | Select-Object -First 1
$hot = Get-HotFix | Sort-Object InstalledOn -Descending | Select-Object -First 1
[pscustomobject]@{
  whea=(cnt $whea); wheaLast=(last $whea)
  bsod=(cnt $bsod); bsodLast=(last $bsod)
  unexpectedShutdown=(cnt $kp41); kp41Last=(last $kp41)
  diskErrors=(cnt $disk)
  appCrashes=(cnt $appc)
  badDevices=@($drv)
  defender= if($mp){[pscustomobject]@{ enabled=$mp.AntivirusEnabled; realtime=$mp.RealTimeProtectionEnabled; sigAgeDays=$mp.AntivirusSignatureAge }}else{$null}
  rebootPending=$pending
  startupCount=$startup
  activated= if($lic){ $lic.LicenseStatus -eq 1 }else{ $null }
  lastUpdate= if($hot.InstalledOn){ $hot.InstalledOn.ToString('yyyy-MM-dd') }else{ $null }
}
