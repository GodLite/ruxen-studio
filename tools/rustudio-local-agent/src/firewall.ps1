
$ErrorActionPreference='Stop'
$p=@(Get-NetFirewallProfile -PolicyStore ActiveStore)
if($p.Count -ne 3 -or @($p|Where-Object {$_.Enabled -ne 'True'}).Count){ exit 2 }
# Rust canonicalize may return the Win32 extended DOS spelling (\\?\D:\...).
# NetSecurity's Program lookup uses the ordinary DOS spelling. Only remove that
# prefix for an absolute local-drive path; never resolve a wildcard/UNC/device alias.
$expected=[string]$env:RUSTUDIO_EXPECT_EXE
if($expected.StartsWith('\\?\',[StringComparison]::Ordinal)){ $expected=$expected.Substring(4) }
if($expected -notmatch '^[A-Za-z]:\\' -or $expected -match '[*?]'){ exit 2 }
$apps=Get-NetFirewallApplicationFilter -PolicyStore ActiveStore -Program $expected
foreach($a in $apps){
 # Require the exact program, independently of the provider's lookup behavior.
 $program=$a.PSObject.Properties['Program']
 if($null -eq $program -or $program.Value -isnot [string] -or -not [string]::Equals($program.Value,$expected,[StringComparison]::OrdinalIgnoreCase)){continue}
 # Package is a Store application SID. The native provider returns null/empty
 # for an ordinary desktop executable without a package condition (or Any).
 # Missing metadata, a SID, whitespace and other restrictions fail closed.
 $package=$a.PSObject.Properties['Package']
 if($null -eq $package){continue}
 $pkg=$package.Value
 if($null -ne $pkg -and ($pkg -isnot [string] -or ($pkg -ne '' -and $pkg -ne 'Any'))){continue}
 foreach($r in @(Get-NetFirewallRule -AssociatedNetFirewallApplicationFilter $a)){
  if("$($r.Enabled)" -ne 'True' -or "$($r.Direction)" -ne 'Outbound' -or "$($r.Action)" -ne 'Block' -or "$($r.Profile)" -ne 'Any'){continue}
  $ad=$r|Get-NetFirewallAddressFilter; $po=$r|Get-NetFirewallPortFilter; $sv=$r|Get-NetFirewallServiceFilter
  $if=$r|Get-NetFirewallInterfaceFilter; $it=$r|Get-NetFirewallInterfaceTypeFilter; $se=$r|Get-NetFirewallSecurityFilter
  if("$($ad.LocalAddress)" -eq 'Any' -and "$($ad.RemoteAddress)" -eq 'Any' -and "$($po.Protocol)" -eq 'Any' -and "$($po.LocalPort)" -eq 'Any' -and "$($po.RemotePort)" -eq 'Any' -and "$($sv.Service)" -eq 'Any' -and "$($if.InterfaceAlias)" -eq 'Any' -and "$($it.InterfaceType)" -eq 'Any' -and "$($se.LocalUser)" -eq 'Any' -and "$($se.RemoteUser)" -eq 'Any' -and "$($se.RemoteMachine)" -eq 'Any'){exit 0}
 }
}
exit 3
