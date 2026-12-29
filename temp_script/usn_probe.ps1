$src = @"
using System;
using System.Runtime.InteropServices;
public static class UsnProbe {
  [DllImport("kernel32.dll", SetLastError=true, CharSet=CharSet.Unicode)]
  static extern IntPtr CreateFileW(string name, uint access, uint share, IntPtr sa, uint disp, uint flags, IntPtr tmpl);
  [DllImport("kernel32.dll", SetLastError=true)]
  static extern bool DeviceIoControl(IntPtr h, uint code, IntPtr inb, uint insz, byte[] outb, uint outsz, out uint ret, IntPtr ov);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  public static void Run() {
    foreach (var vol in new string[]{@"\\.\C:", @"\\.\D:"}) {
      IntPtr h = CreateFileW(vol, 0x80000000u, 3u, IntPtr.Zero, 3u, 0x02000000u, IntPtr.Zero);
      if (h == (IntPtr)(-1)) { Console.WriteLine(vol + " open err=" + Marshal.GetLastWin32Error()); continue; }
      uint ret; byte[] ob = new byte[64];
      bool ok = DeviceIoControl(h, 0x00090090u, IntPtr.Zero, 0u, ob, 64u, out ret, IntPtr.Zero);
      Console.WriteLine(vol + " QUERY " + (ok ? ("OK id=0x" + BitConverter.ToUInt64(ob,0).ToString("x")) : "err=" + Marshal.GetLastWin32Error()));
      uint[] med = new uint[4];
      med[2] = 2u;
      GCHandle g = GCHandle.Alloc(med, GCHandleType.Pinned);
      IntPtr pm = g.AddrOfPinnedObject();
      bool ok2 = DeviceIoControl(h, 0x000900B0u, pm, 16u, ob, (uint)ob.Length, out ret, IntPtr.Zero);
      g.Free();
      Console.WriteLine(vol + " ENUM " + (ok2 ? ("OK bytes=" + ret) : "err=" + Marshal.GetLastWin32Error()));
      CloseHandle(h);
    }
  }
}
"@
Add-Type -TypeDefinition $src
[UsnProbe]::Run()
