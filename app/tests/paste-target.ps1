param([Parameter(Mandatory)][string]$Directory)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class PasteTestFocus {
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint a, uint b, bool attach);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
}
'@
[void](New-Item -ItemType Directory -Force -Path $Directory)
$form = New-Object Windows.Forms.Form
$form.Text = 'Vozbit — prueba de entrega completa'
$form.Width = 600; $form.Height = 300
$field = New-Object Windows.Forms.TextBox
$field.Multiline = $true; $field.Dock = 'Fill'; $field.MaxLength = 2000000
$field.Text = 'Destino: '
$form.Controls.Add($field)
$timer = New-Object Windows.Forms.Timer
$timer.Interval = 40
$timer.Add_Tick({
    [IO.File]::WriteAllText((Join-Path $Directory 'texto.txt'), $field.Text, [Text.UTF8Encoding]::new($false))
    if (Test-Path (Join-Path $Directory 'cerrar')) { $form.Close() }
})
$form.Add_Shown({
    $foreground = [PasteTestFocus]::GetForegroundWindow()
    $a = [PasteTestFocus]::GetWindowThreadProcessId($foreground, [IntPtr]::Zero)
    $b = [PasteTestFocus]::GetWindowThreadProcessId($form.Handle, [IntPtr]::Zero)
    $attached = $a -ne $b -and $a -ne 0 -and $b -ne 0
    if ($attached) { [void][PasteTestFocus]::AttachThreadInput($a, $b, $true) }
    try { [void][PasteTestFocus]::SetForegroundWindow($form.Handle); [void]$field.Focus(); $field.SelectionStart = $field.TextLength }
    finally { if ($attached) { [void][PasteTestFocus]::AttachThreadInput($a, $b, $false) } }
    [IO.File]::WriteAllText((Join-Path $Directory 'listo'), $PID.ToString())
    $timer.Start()
})
try { [Windows.Forms.Application]::Run($form) } finally { $timer.Dispose(); $form.Dispose() }
