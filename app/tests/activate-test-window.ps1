param([Parameter(Mandatory)][int]$TargetProcessId,[string]$ProbePath,[double]$Scale=1,[switch]$PressTab)
$ErrorActionPreference='Stop'
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class TestWindowActivation {
 [StructLayout(LayoutKind.Sequential)] public struct Point { public int X; public int Y; }
 [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
 [DllImport("user32.dll", EntryPoint="GetWindowThreadProcessId")] public static extern uint WindowOwner(IntPtr h, out uint p);
 [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
 [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a,uint b,bool attach);
 [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
 [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h,int command);
 [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
 [DllImport("user32.dll")] public static extern bool GetCursorPos(out Point point);
 [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h,ref Point point);
 [DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint x,uint y,uint data,UIntPtr extra);
 [DllImport("user32.dll")] public static extern void keybd_event(byte key,byte scan,uint flags,UIntPtr extra);
}
'@
[void][TestWindowActivation]::SetProcessDpiAwarenessContext([IntPtr]::new(-4))
$window=[IntPtr]::Zero
for($i=0;$i -lt 60;$i++) {
 $process=Get-Process -Id $TargetProcessId
 $process.Refresh(); $window=$process.MainWindowHandle
 if($window -ne [IntPtr]::Zero){break}; Start-Sleep -Milliseconds 50
}
if($window -eq [IntPtr]::Zero){throw 'No existe la ventana aislada de prueba'}
$foreground=[TestWindowActivation]::GetWindowThreadProcessId([TestWindowActivation]::GetForegroundWindow(),[IntPtr]::Zero)
$current=[TestWindowActivation]::GetCurrentThreadId()
$attached=$foreground -ne 0 -and $foreground -ne $current
if($attached){[void][TestWindowActivation]::AttachThreadInput($current,$foreground,$true)}
try { [void][TestWindowActivation]::ShowWindow($window,9); [void][TestWindowActivation]::SetForegroundWindow($window) }
finally { if($attached){[void][TestWindowActivation]::AttachThreadInput($current,$foreground,$false)} }
if($PressTab){$owner=[uint32]0;[void][TestWindowActivation]::WindowOwner([TestWindowActivation]::GetForegroundWindow(),[ref]$owner);if($owner-ne$TargetProcessId){throw 'The isolated browser did not activate'};[TestWindowActivation]::keybd_event(9,0,0,[UIntPtr]::Zero);[TestWindowActivation]::keybd_event(9,0,2,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;return}
# Exercise the native desktop input path. CDP-only focus does not consistently
# focus Chrome's native render widget for contenteditable editors.
if([TestWindowActivation]::GetForegroundWindow() -eq $window){
 $old=[TestWindowActivation+Point]::new(); [void][TestWindowActivation]::GetCursorPos([ref]$old)
 $point=[TestWindowActivation+Point]::new(); $point.X=[int](160*$Scale); $point.Y=[int](130*$Scale)
 [void][TestWindowActivation]::ClientToScreen($window,[ref]$point)
 [void][TestWindowActivation]::SetCursorPos($point.X,$point.Y)
 [TestWindowActivation]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
 [TestWindowActivation]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
 [void][TestWindowActivation]::SetCursorPos($old.X,$old.Y)
}
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root=[System.Windows.Automation.AutomationElement]::FromHandle($window)
$condition=[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty,'Mensaje')
for($i=0;$i -lt 20;$i++) {
 $editor=$root.FindFirst([System.Windows.Automation.TreeScope]::Descendants,$condition)
 if($editor){
  $editor.SetFocus()
  # A CDP click does not pass through Windows low-level mouse hooks. Exercise
  # the actual chosen-field gesture inside this owned editor, after focus settles.
  if([TestWindowActivation]::GetForegroundWindow()-eq$window){
   $bounds=$editor.Current.BoundingRectangle
   if(!$bounds.IsEmpty-and$bounds.Width-gt2-and$bounds.Height-gt2){
    $before=[TestWindowActivation+Point]::new();[void][TestWindowActivation]::GetCursorPos([ref]$before)
    [void][TestWindowActivation]::SetCursorPos([int]($bounds.Left+[Math]::Min(25,$bounds.Width/2)),[int]($bounds.Top+[Math]::Min(20,$bounds.Height/2)))
    [TestWindowActivation]::mouse_event(2,0,0,0,[UIntPtr]::Zero);[TestWindowActivation]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    [void][TestWindowActivation]::SetCursorPos($before.X,$before.Y)
   }
  }
  if($ProbePath){
   $v=$null; $t=$null
   $hasValue=$editor.TryGetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern,[ref]$v)
   $hasText=$editor.TryGetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern,[ref]$t)
   $probe=@{control=$editor.Current.ControlType.ProgrammaticName;focusable=$editor.Current.IsKeyboardFocusable;hasValue=$hasValue;hasText=$hasText}
   if($hasValue){$probe.readOnly=$v.Current.IsReadOnly}
   [IO.File]::WriteAllText($ProbePath,($probe|ConvertTo-Json -Compress))
  }
  break
 }
 Start-Sleep -Milliseconds 50
}
