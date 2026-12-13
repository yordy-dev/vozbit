param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class DestinationFixtureInput {
 [StructLayout(LayoutKind.Sequential)] public struct Point { public int X; public int Y; }
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,IntPtr p);
 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a,uint b,bool attach);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point point);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("user32.dll")] public static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
}
'@
function Click-Control($form,$control) {
 $thread=[DestinationFixtureInput]::GetWindowThreadProcessId([DestinationFixtureInput]::GetForegroundWindow(),[IntPtr]::Zero)
 $current=[DestinationFixtureInput]::GetCurrentThreadId();$attach=$thread-ne0-and$thread-ne$current
 if($attach){[void][DestinationFixtureInput]::AttachThreadInput($current,$thread,$true)}
 try{$form.Show();[void][DestinationFixtureInput]::SetForegroundWindow($form.Handle)}finally{if($attach){[void][DestinationFixtureInput]::AttachThreadInput($current,$thread,$false)}}
 $old=[DestinationFixtureInput+Point]::new();[void][DestinationFixtureInput]::GetCursorPos([ref]$old)
 $point=$control.PointToScreen([Drawing.Point]::new(25,15))
 [void][DestinationFixtureInput]::SetCursorPos($point.X,$point.Y)
 [DestinationFixtureInput]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[DestinationFixtureInput]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 [Windows.Forms.Application]::DoEvents()
 [void][DestinationFixtureInput]::SetCursorPos($old.X,$old.Y)
}
$form=[Windows.Forms.Form]::new();$form.Text='Vozbit — editor aislado';$form.Size=[Drawing.Size]::new(560,440)
$a=[Windows.Forms.TextBox]::new();$a.Multiline=$true;$a.AccessibleName='Mensaje A';$a.SetBounds(20,35,490,110);$a.TabIndex=0
$b=[Windows.Forms.TextBox]::new();$b.Multiline=$true;$b.AccessibleName='Mensaje B';$b.SetBounds(20,175,490,110);$b.TabIndex=1
$form.Controls.AddRange(@($a,$b))
$reader=[Windows.Forms.Form]::new();$reader.Text='Vozbit — solo lectura';$reader.Size=[Drawing.Size]::new(400,240)
$readonly=[Windows.Forms.TextBox]::new();$readonly.Multiline=$true;$readonly.ReadOnly=$true;$readonly.Text='Contenido de consulta. No es un destino de dictado.';$readonly.SetBounds(15,20,340,120);$reader.Controls.Add($readonly)
$script:changesA=0;$script:changesB=0;$a.add_TextChanged({$script:changesA++});$b.add_TextChanged({$script:changesB++})
$context=[Windows.Forms.ApplicationContext]::new();$form.Show();$reader.Show()
[IO.File]::WriteAllText((Join-Path $Directory 'ready.json'),(@{pid=$PID;native=$true}|ConvertTo-Json -Compress))
$script:sequence=1
$timer=[Windows.Forms.Timer]::new();$timer.Interval=25
$timer.add_Tick({
 try {
  if(Test-Path -LiteralPath (Join-Path $Directory 'quit')){$timer.Stop();$form.Close();$reader.Close();$context.ExitThread();return}
  $path=Join-Path $Directory "command-$script:sequence.json"
  if(!(Test-Path -LiteralPath $path)){return}
  try{$request=[IO.File]::ReadAllText($path)|ConvertFrom-Json}catch{return}
  $timer.Stop()
  $result=@{}
  switch($request.operation){
   'focus' {$control=if($request.page-eq'b'){$b}else{$a};$control.Multiline=-not[bool]$request.password;$control.UseSystemPasswordChar=[bool]$request.password;if($null-ne$request.value){$control.Text=$request.value};Click-Control $form $control;$control.SelectionStart=if($null-ne$request.start){[int]$request.start}else{$control.TextLength};$control.SelectionLength=0;$script:changesA=0;$script:changesB=0;$result=@{focused=$control.Focused;start=$control.SelectionStart;length=$control.SelectionLength}}
   'navigate' {Click-Control $reader $readonly;$result=@{reader=$true}}
   'tab' {[DestinationFixtureInput]::keybd_event(9,0,0,[UIntPtr]::Zero);[DestinationFixtureInput]::keybd_event(9,0,2,[UIntPtr]::Zero);[Windows.Forms.Application]::DoEvents();$result=@{b=$b.Focused}}
   'read' {$result=@{a=$a.Text;b=$b.Text;readonly=$readonly.Text;changesA=$script:changesA;changesB=$script:changesB;readerActive=([DestinationFixtureInput]::GetForegroundWindow()-eq$reader.Handle);aStart=$a.SelectionStart;aLength=$a.SelectionLength;bStart=$b.SelectionStart;bLength=$b.SelectionLength}}
   'destroy' {$a.Dispose();$result=@{destroyed=$true}}
   default {throw 'Unknown fixture operation'}
  }
  [IO.File]::WriteAllText((Join-Path $Directory "response-$script:sequence.json"),(@{ok=$true;result=$result}|ConvertTo-Json -Compress -Depth 5));$script:sequence++;$timer.Start()
 }catch{[IO.File]::WriteAllText((Join-Path $Directory 'error.txt'),($_|Out-String));$timer.Stop();$context.ExitThread()}
})
$timer.Start();[Windows.Forms.Application]::Run($context);$timer.Dispose();$form.Dispose();$reader.Dispose()
