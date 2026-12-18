using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Threading;

#if NEWVER
[assembly: AssemblyVersion("0.8.16.0")]
[assembly: AssemblyFileVersion("0.8.16.0")]
#else
[assembly: AssemblyVersion("0.8.15.0")]
[assembly: AssemblyFileVersion("0.8.15.0")]
#endif

class Holder
{
    [DllImport("version.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern uint GetFileVersionInfoSizeW(string name, out uint handle);

    [DllImport("version.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool GetFileVersionInfoW(string name, uint handle, uint len, IntPtr data);

    [DllImport("version.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    static extern bool VerQueryValueW(IntPtr block, string sub, out IntPtr ptr, out uint len);

    static string ReadApiVersion(string path)
    {
        uint h;
        uint size = GetFileVersionInfoSizeW(path, out h);
        if (size == 0) return "ERR:size:" + Marshal.GetLastWin32Error();
        IntPtr buf = Marshal.AllocHGlobal((int)size);
        try
        {
            if (!GetFileVersionInfoW(path, 0, size, buf))
                return "ERR:get:" + Marshal.GetLastWin32Error();
            IntPtr ptr;
            uint len;
            if (!VerQueryValueW(buf, "\\", out ptr, out len) || ptr == IntPtr.Zero)
                return "ERR:query:" + Marshal.GetLastWin32Error();
            int sig = Marshal.ReadInt32(ptr, 0);
            if (sig != unchecked((int)0xFEEF04BD))
                return "ERR:sig:" + sig.ToString("X8");
            uint ms = unchecked((uint)Marshal.ReadInt32(ptr, 8));
            uint ls = unchecked((uint)Marshal.ReadInt32(ptr, 12));
            return string.Format("{0}.{1}.{2}.{3}", ms >> 16, ms & 0xffff, ls >> 16, ls & 0xffff);
        }
        finally
        {
            Marshal.FreeHGlobal(buf);
        }
    }

    static string TryApi(string path)
    {
        try { return ReadApiVersion(path); }
        catch (Exception e) { return "ERR:exception:" + e.GetType().Name + ":" + e.Message; }
    }

    static string TryNet(string path)
    {
        try { return FileVersionInfo.GetVersionInfo(path).FileVersion; }
        catch (Exception e) { return "ERR:exception:" + e.GetType().Name + ":" + e.Message; }
    }

    static string TrySha(string path)
    {
        try
        {
            using (var sha = SHA256.Create())
            using (var fs = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            {
                byte[] hash = sha.ComputeHash(fs);
                var sb = new StringBuilder();
                foreach (byte b in hash) sb.Append(b.ToString("x2"));
                return sb.ToString();
            }
        }
        catch (Exception e) { return "ERR:exception:" + e.GetType().Name + ":" + e.Message; }
    }

    static void Log(string log, string line)
    {
        File.AppendAllText(log, DateTime.Now.ToString("HH:mm:ss.fff") + " " + line + Environment.NewLine, new UTF8Encoding(false));
    }

    static int Main(string[] args)
    {
        if (args.Length < 3) return 2;
        string log = args[0], ready = args[1], go = args[2];
        string mode = args.Length > 3 ? args[3] : "";
        string alt = args.Length > 4 ? args[4] : "";
        string exe = Process.GetCurrentProcess().MainModule.FileName;
        Log(log, "path=" + exe);
        Log(log, "mode=" + mode);
        if (mode != "nopre")
        {
            Log(log, "before_api=" + TryApi(exe));
            Log(log, "before_net=" + TryNet(exe));
        }
        Log(log, "before_sha=" + TrySha(exe));
        File.WriteAllText(ready, "ready");
        var sw = Stopwatch.StartNew();
        while (!File.Exists(go) && sw.ElapsedMilliseconds < 30000) Thread.Sleep(50);
        Log(log, "go_seen=" + File.Exists(go));
        Log(log, "after_api=" + TryApi(exe));
        Log(log, "after_net=" + TryNet(exe));
        Log(log, "after_sha=" + TrySha(exe));
        if (alt.Length > 0)
        {
            Log(log, "alt_path=" + alt);
            Log(log, "alt_api=" + TryApi(alt));
            Log(log, "alt_net=" + TryNet(alt));
            Log(log, "alt_sha=" + TrySha(alt));
        }
        Thread.Sleep(500);
        return 0;
    }
}
