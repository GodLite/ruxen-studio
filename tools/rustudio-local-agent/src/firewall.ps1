
$ErrorActionPreference='Stop'
$p=@(Get-NetFirewallProfile -PolicyStore ActiveStore)
if($p.Count -ne 3 -or @($p|Where-Object {$_.Enabled -ne 'True'}).Count){ exit 2 }
$apps=Get-NetFirewallApplicationFilter -PolicyStore ActiveStore -Program $env:RUSTUDIO_EXPECT_EXE
foreach($a in $apps){
 foreach($r in @(Get-NetFirewallRule -AssociatedNetFirewallApplicationFilter $a)){
  if("$($r.Enabled)" -ne 'True' -or "$($r.Direction)" -ne 'Outbound' -or "$($r.Action)" -ne 'Block' -or "$($r.Profile)" -ne 'Any'){continue}
  $ad=$r|Get-NetFirewallAddressFilter; $po=$r|Get-NetFirewallPortFilter; $sv=$r|Get-NetFirewallServiceFilter
  $if=$r|Get-NetFirewallInterfaceFilter; $it=$r|Get-NetFirewallInterfaceTypeFilter; $se=$r|Get-NetFirewallSecurityFilter
  if("$($ad.LocalAddress)" -eq 'Any' -and "$($ad.RemoteAddress)" -eq 'Any' -and "$($po.Protocol)" -eq 'Any' -and "$($po.LocalPort)" -eq 'Any' -and "$($po.RemotePort)" -eq 'Any' -and "$($sv.Service)" -eq 'Any' -and "$($if.InterfaceAlias)" -eq 'Any' -and "$($it.InterfaceType)" -eq 'Any' -and "$($a.Package)" -eq 'Any' -and "$($se.LocalUser)" -eq 'Any' -and "$($se.RemoteUser)" -eq 'Any' -and "$($se.RemoteMachine)" -eq 'Any'){exit 0}
 }
}
exit 3
