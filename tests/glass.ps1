param([string]$ExePath='target/release/meowsic.exe',[switch]$Smoke,[switch]$HomeView,[switch]$Island,[switch]$Child,[string]$DesktopName)
$ErrorActionPreference="Stop"
# Render only on a new, non-interactive test desktop. Never switch desktops.
Add-Type @"
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.ComponentModel;
public static class PrivateDisplay {
  [StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]
  struct StartInfo {
    public int cb;
    public string reserved, desktop, title;
    public int x,y,w,h,xc,yc,fill,flags;
    public short show,res;
    public IntPtr reserved2,input,output,error;
  }
  [StructLayout(LayoutKind.Sequential)]
  struct ProcessInfo {public IntPtr process, thread; public int pid,tid;}
  [DllImport("user32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
  static extern IntPtr CreateDesktop(string name,IntPtr device,IntPtr mode,uint flags,uint access,IntPtr sa);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr d);
  [DllImport("user32.dll")] static extern IntPtr GetThreadDesktop(uint tid);
  [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
  [DllImport("user32.dll",CharSet=CharSet.Unicode)] static extern bool GetUserObjectInformation(IntPtr o,int i,StringBuilder s,uint len,out uint needed);
  [DllImport("kernel32.dll",CharSet=CharSet.Unicode,SetLastError=true)]
  static extern bool CreateProcess(string app,StringBuilder command,IntPtr ps,IntPtr ts,bool inherit,uint flags,IntPtr env,string cwd,ref StartInfo si,out ProcessInfo pi);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h,uint t);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr h,out uint status);
  public static string Name(){
    var s=new StringBuilder(512);uint n;
    GetUserObjectInformation(GetThreadDesktop(GetCurrentThreadId()),2,s,1024,out n);
    return s.ToString();
  }
  public static uint Run(string desktop,string exe,string args,string cwd){
    var d=CreateDesktop(desktop,IntPtr.Zero,IntPtr.Zero,0,0x1ff,IntPtr.Zero);
    if(d==IntPtr.Zero)throw new Win32Exception();
    try{
      var si=new StartInfo();si.cb=Marshal.SizeOf(si);si.desktop=desktop;
      ProcessInfo p;
      if(!CreateProcess(exe,new StringBuilder(args),IntPtr.Zero,IntPtr.Zero,false,0x08000000,IntPtr.Zero,cwd,ref si,out p))throw new Win32Exception();
      try{
        if(WaitForSingleObject(p.process,100000)!=0)throw new Exception("test timeout");
        uint status;GetExitCodeProcess(p.process,out status);return status;
      }finally{CloseHandle(p.thread);CloseHandle(p.process);}
    }finally{CloseDesktop(d);}
  }
}
"@
if(!$Child){
    $desktopName='MeowsicTest'+[Guid]::NewGuid().ToString('N')
    $shell=(Get-Process -Id $PID).Path
    $cmd='"'+$shell+'" -NoProfile -File "'+$PSCommandPath+'" -Child -DesktopName '+$desktopName+' -ExePath "'+(Get-Item $ExePath).FullName+'"'
    if($Smoke){$cmd+=' -Smoke'}
    if($HomeView){$cmd+=' -HomeView'}
    if($Island){$cmd+=' -Island'}
    $status=[PrivateDisplay]::Run($desktopName,$shell,$cmd,(Get-Location).Path)
    Get-Content "target/$desktopName.log" -ErrorAction SilentlyContinue
    if($status){exit $status}
    # Keep failure evidence. On success only unlink the files this probe produces.
    $root=(Get-Item -LiteralPath (Join-Path $PSScriptRoot '..\target')).FullName
    $dir=Join-Path $root $desktopName
    if($desktopName -match '^MeowsicTest[0-9a-f]{32}$' -and (Test-Path -LiteralPath $dir) -and
       !((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint) -and
       !((Get-Item -LiteralPath $dir).Attributes -band [IO.FileAttributes]::ReparsePoint)){
        $files=Get-ChildItem -LiteralPath $dir -Force -Recurse
        if(!($files | Where-Object {($_.Attributes -band [IO.FileAttributes]::ReparsePoint) -or !$_.FullName.StartsWith($dir+'\')})){
            foreach($item in $files){
                if(!$item.PSIsContainer -and $item.Name -in 'out.txt','err.txt','library.db','config.json'){
                    Remove-Item -LiteralPath $item.FullName -Force
                }
            }
            foreach($sub in ($files | Where-Object PSIsContainer | Sort-Object { $_.FullName.Length } -Descending)){
                if(!(Get-ChildItem -LiteralPath $sub.FullName -Force)){[IO.Directory]::Delete($sub.FullName,$false)}
            }
            if(!(Get-ChildItem -LiteralPath $dir -Force)){[IO.Directory]::Delete($dir,$false)}
            Remove-Item -LiteralPath (Join-Path $root "$desktopName.log") -ErrorAction SilentlyContinue
        }
    }
    exit
}
if([PrivateDisplay]::Name() -ne $DesktopName -or $DesktopName -notmatch '^MeowsicTest[0-9a-f]{32}$'){throw "Not a test desktop"}

$log="target/$DesktopName.log"
function Write-Result([string]$message){Add-Content -LiteralPath $log -Value $message}
trap { Write-Result $_.Exception.Message; exit 1 }
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class ProbeWindow {
[DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr hwnd,int mode);
[DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr hwnd);
[DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr hwnd,int index);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int w,int h,uint flags);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[void][ProbeWindow]::SetProcessDPIAware()
$dir=[IO.Directory]::CreateDirectory((Join-Path (Resolve-Path target) $DesktopName)).FullName
$env:LOCALAPPDATA=$dir
$exe=(Get-Item $ExePath).FullName
if($Island){
    $env:APPDATA=$dir
    foreach($mode in 'attached','standalone','detach'){
        $info=[Diagnostics.ProcessStartInfo]::new($exe,'--windows-island --smoke')
        $info.UseShellExecute=$false
        $info.CreateNoWindow=$true
        $info.WindowStyle='Hidden'
        $info.RedirectStandardInput=$true
        $info.RedirectStandardOutput=$true
        $info.RedirectStandardError=$true
        $info.StandardOutputEncoding=[Text.Encoding]::UTF8
        if($mode -ne 'standalone'){$info.Arguments+=' --meowsic-host --share-lyrics'}
        $childProc=[Diagnostics.Process]::Start($info)
        try{
            Write-Result "Rustamic $mode PID $($childProc.Id)"
            if($mode -ne 'standalone'){
                $childProc.StandardInput.WriteLine('studio')
                if($mode -eq 'detach'){$childProc.StandardInput.WriteLine('detach')}
                Start-Sleep -Milliseconds 1800
                $childProc.Refresh()
                if($childProc.HasExited){throw "Rustamic ended before EOF"}
                Write-Result "Island ws=$($childProc.WorkingSet64) private=$($childProc.PrivateMemorySize64)"
                $childProc.StandardInput.Close()
                if($mode -eq 'detach'){
                    if($childProc.WaitForExit(600)){throw 'Detached island quit on EOF'}
                    if(!$childProc.CloseMainWindow()){throw 'No standalone window'}
                }
            }
            if(!$childProc.WaitForExit(15000)){throw "Island did not shut down"}
            $result=$childProc.StandardOutput.ReadToEnd()
            $payload=$result -split '\r?\n' | Where-Object { $_.StartsWith('["Probe|Rustamic|45|"') }
            if($mode -ne 'standalone'){
                if(!$payload){throw 'No lyrics packet from Rustamic'}
                $packet = ConvertFrom-Json -InputObject $payload
                if($packet[1][0].time_secs -ne 1.125 -or $packet[1][0].text -ne ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('xJDhu5NuZyBi4buZ')))){
                    throw 'Invalid timestamp or UTF-8 text in Rustamic packet'
                }
                Write-Result 'Rustamic lyrics IPC OK'
            }elseif($payload){throw 'Unexpected packet from standalone Rustamic'}
            if($childProc.ExitCode -or $result -notmatch 'RUSTAMIC_STUDIO_OPEN'){
                Write-Result $childProc.StandardError.ReadToEnd()
                throw 'Rustamic Studio failed'
            }
        }finally{
            if(!$childProc.HasExited){Stop-Process -InputObject $childProc}
        }
    }
    Write-Result 'OK Studio, EOF, standalone, detach'
    exit
}
if($Smoke -or $HomeView){
    $cases='--smoke --glass --sample --settings','--smoke --glass --fallback --settings','--smoke --glass --search --ricky','--smoke --search --cinema --no-lyrics'
    if($HomeView){$cases=@('--smoke --sample --cinema --tall','--smoke --home --tall','--smoke --home --light --compact')}
    if($env:MEOWSIC_TEST_RADIO){$cases=@('--smoke --search --queue')}
    if($env:MEOWSIC_TEST_SAVED){$cases=@('--smoke --sample --cinema --tall','--smoke --search --queue --saved')}
    if($env:MEOWSIC_TEST_SEARCH){$cases=@('--smoke --search --compact --light','--smoke --search --glass')}
    if($env:MEOWSIC_RAM_PROBE){$cases=@('--smoke --home --tall')}
    foreach($options in $cases){
        $p=Start-Process -FilePath $exe -WindowStyle Hidden -PassThru -ArgumentList $options -RedirectStandardOutput "$dir/out.txt" -RedirectStandardError "$dir/err.txt"
        Write-Result "PID $($p.Id) $options"
        if($env:MEOWSIC_RAM_PROBE){
            $peakWS=0L
            $peakPrivate=0L
            $timer=[Diagnostics.Stopwatch]::StartNew()
            while(!$p.WaitForExit(50) -and $timer.ElapsedMilliseconds -lt 40000){
                $p.Refresh()
                if($p.HasExited){break}
                $peakWS=[math]::Max($peakWS,$p.WorkingSet64)
                $peakPrivate=[math]::Max($peakPrivate,$p.PrivateMemorySize64)
            }
            Write-Result "RAM peak ws=$peakWS private=$peakPrivate"
        }
        if(!$p.WaitForExit(80000)){if(!$p.HasExited){Stop-Process -InputObject $p};throw "Smoke timeout"}
        Get-Content "$dir/out.txt" |ForEach-Object { Write-Result $_ }
        if($p.ExitCode -or !(Select-String -Path "$dir/out.txt" -Pattern 'RENDER_OK' -Quiet)){Get-Content "$dir/err.txt"|ForEach-Object {Write-Result $_};throw "Smoke failed"}
        if($options -eq '--smoke --sample --cinema --tall'){
            $bin=Split-Path -Parent $exe
            Copy-Item -LiteralPath (Join-Path $bin 'meowsic.png') -Destination (Join-Path $bin 'meowsic-cinema-cover.png') -Force
        }
    }
    exit
}
$dbFolder=[IO.Directory]::CreateDirectory((Join-Path $dir "Meowsic-Rust")).FullName
rtk proxy sqlite3.exe "$dbFolder\library.db" "CREATE TABLE preferences(key TEXT PRIMARY KEY,value INTEGER NOT NULL); INSERT INTO preferences VALUES('appearance',2);"
if($LASTEXITCODE){throw "Cannot create fixture"}
$p=Start-Process -FilePath $exe -WindowStyle Hidden -PassThru -RedirectStandardError "$dir/err.txt"
try{
    Write-Result "PID $($p.Id) startup"
    for($i=0;$i -lt 300;$i++){
        if($p.HasExited){throw "Test process exited before startup"}
        $p.Refresh()
        if($p.MainWindowHandle -ne 0 -and $p.MainWindowTitle -eq "Meowsic"){break}
        Start-Sleep -Milliseconds 50
    }
    $h=$p.MainWindowHandle
    if($h -eq 0 -or $p.MainWindowTitle -ne "Meowsic"){throw "No test window"}
    function Test-FrameState([bool]$maximized){
        Start-Sleep -Milliseconds 420
        $style=[ProbeWindow]::GetWindowLong($h,-20)
        Write-Result "PID $($p.Id) zoom=$([ProbeWindow]::IsZoomed($h)), exstyle=$($style.ToString('X'))"
        if($p.HasExited -or ([ProbeWindow]::IsZoomed($h) -ne $maximized)){throw 'Window state did not change'}
        if(!($style -band 0x00200000)){throw "Unexpected redirection bitmap"}
    }
    if($env:MEOWSIC_RAM_PROBE){
        foreach($n in 1..3){
            Start-Sleep -Seconds $(if($n -eq 1){10}else{2})
            $p.Refresh()
            $count=rtk proxy sqlite3.exe "$dbFolder/library.db" "select count(*) from config where key='home-songs';"
            Write-Result "RAM $($p.Id) #$n ws=$($p.WorkingSet64) private=$($p.PrivateMemorySize64) ready=$count"
        }
    }
    if($env:MEOWSIC_TEST_HOME_WAIT_MS){
        Start-Sleep -Milliseconds ([int]$env:MEOWSIC_TEST_HOME_WAIT_MS)
    }
    foreach($size in @(@(1250,735),@(1770,1140))){
        [void][ProbeWindow]::SetWindowPos($h,[IntPtr]::Zero,0,110,$size[0],$size[1],0x40)
        Test-FrameState $false
        [void][ProbeWindow]::ShowWindowAsync($h,3)
        Test-FrameState $true
        [void][ProbeWindow]::ShowWindowAsync($h,9)
        Test-FrameState $false
    }
}finally{
    if(!$p.HasExited){
        $p.Refresh()
        $timer=[Diagnostics.Stopwatch]::StartNew()
        $sent=$p.CloseMainWindow()
        if(!$sent -or !$p.WaitForExit(5000)){
            Write-Result "PID $($p.Id) close requested=$sent"
            if(!$p.HasExited){Stop-Process -InputObject $p}
            throw 'Test window failed to close'
        }
        Write-Result "PID $($p.Id) closed in $($timer.ElapsedMilliseconds) ms"
    }
}
Write-Result 'OK two resize/maximize/restore cycles with WS_EX_NOREDIRECTIONBITMAP'

