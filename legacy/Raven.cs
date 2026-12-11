using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.Sockets;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;

static class Gamma
{
    [DllImport("gdi32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateDC(string drv, string dev, string o, IntPtr d);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern bool SetDeviceGammaRamp(IntPtr dc, ushort[] ramp);

    static double Clamp(double x) { return x < 0 ? 0 : x > 1 ? 1 : x; }

    public const int N = 14;

    // v: 0 Bright 1 Contrast 2 Exposure 3 Gamma 4 Shadows 5 Highlights 6 Blacks 7 Whites 8 Temp 9 Tint 10 R 11 G 12 B 13 DarkLift
    public static double Map(double x, double[] v, int ch)
    {
        x *= Math.Pow(2, v[2] * 2);
        double k = Math.Pow(1000, Math.Abs(v[13])) - 1; // log curve: lifts near-black hard, keeps true black at 0
        if (k > 1e-6) x = v[13] > 0 ? Math.Log(1 + k * Clamp(x)) / Math.Log(1 + k) : (Math.Exp(Clamp(x) * Math.Log(1 + k)) - 1) / k;
        double lo = v[6] * 0.15, hi = 1 + v[7] * 0.25;
        x = Clamp(lo + x * (hi - lo));
        double s = v[4] > 0 ? v[4] * 0.4 : v[4] * 0.14;
        double h = v[5] > 0 ? v[5] * 0.14 : v[5] * 0.4;
        x += s * 6.75 * x * (1 - x) * (1 - x) + h * 6.75 * x * x * (1 - x);
        x = (x - 0.5) * Math.Pow(2, v[1]) + 0.5;
        x += v[0] * 0.3;
        x = Math.Pow(Clamp(x), Math.Pow(2, -v[3] * 1.5));
        double gain = ch == 0 ? 1 + v[10] * 0.5 + v[8] * 0.2
                    : ch == 1 ? 1 + v[11] * 0.5 - v[9] * 0.2
                    : 1 + v[12] * 0.5 - v[8] * 0.2;
        return Clamp(x * gain);
    }

    public static int Apply(double[] v)
    {
        var ramp = new ushort[768];
        for (int ch = 0; ch < 3; ch++)
            for (int i = 0; i < 256; i++)
                ramp[ch * 256 + i] = (ushort)Math.Round(Map(i / 255.0, v, ch) * 65535);
        int ok = 0;
        foreach (var s in Screen.AllScreens)
        {
            IntPtr dc = CreateDC(null, s.DeviceName, null, IntPtr.Zero);
            if (dc == IntPtr.Zero) continue;
            if (SetDeviceGammaRamp(dc, ramp)) ok++;
            DeleteDC(dc);
        }
        return ok;
    }

    // ponytail: restores linear ramp, not the ICC-calibrated one; re-login restores calibration if you use one
    public static void Restore() { Apply(new double[N]); }
}

static class Nv
{
    [DllImport("nvapi64.dll", EntryPoint = "nvapi_QueryInterface")] static extern IntPtr Query(uint id);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Fn0();
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int FnOut(out IntPtr s);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Fn1(IntPtr s);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int FnFindApp(IntPtr s, IntPtr name, out IntPtr prof, IntPtr app);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int FnFindProf(IntPtr s, IntPtr name, out IntPtr prof);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int Fn2(IntPtr s, IntPtr prof, IntPtr data);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int FnSet(IntPtr s, IntPtr prof, IntPtr setting, uint a, uint b);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int FnCreateProf(IntPtr s, IntPtr data, out IntPtr prof);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int FnGet(IntPtr s, IntPtr prof, uint id, IntPtr setting, ref uint unused);
    [UnmanagedFunctionPointer(CallingConvention.Cdecl)] delegate int FnEnum(IntPtr s, IntPtr prof, uint start, ref uint count, IntPtr arr);

    const uint ENABLED_APIS = 0xB0CC0875, ENABLE = 0xB0D384C0, VK_PRESENT = 0x20D690F8;
    public const int OK = 0, ALL_APIS = 7;
    const int NO_SETTING = -160, NO_PROFILE = -163, NO_APP = -166;
    const int STR = 4096, APP_SIZE = 12296, SET_SIZE = 12320, PROF_SIZE = 4116, SET_ID = 4100, SET_VALUE = 8220;
    const string PROFILE = "Roblox";

    static T Fn<T>(uint id) where T : class
    {
        IntPtr p = Query(id);
        if (p == IntPtr.Zero) throw new EntryPointNotFoundException("nvapi 0x" + id.ToString("X8"));
        return (T)(object)Marshal.GetDelegateForFunctionPointer(p, typeof(T));
    }

    static IntPtr Buf(int size, int ver, string text, int text_at)
    {
        IntPtr b = Marshal.AllocHGlobal(size);
        Marshal.Copy(new byte[size], 0, b, size);
        if (ver > 0) Marshal.WriteInt32(b, size | (ver << 16));
        if (text != null)
        {
            byte[] s = Encoding.Unicode.GetBytes(text);
            Marshal.Copy(s, 0, b + text_at, Math.Min(s.Length, STR - 2));
        }
        return b;
    }

    public static string Gpu()
    {
        using (var cls = Microsoft.Win32.Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}"))
        {
            if (cls == null) return null;
            foreach (string k in cls.GetSubKeyNames().Where(n => n.All(char.IsDigit)))
                using (var dev = cls.OpenSubKey(k))
                {
                    string d = dev == null ? null : dev.GetValue("DriverDesc") as string;
                    if (d != null && d.IndexOf("NVIDIA", StringComparison.OrdinalIgnoreCase) >= 0) return d;
                }
        }
        return null;
    }

    public static bool Capable(string gpu) { return gpu != null && Regex.IsMatch(gpu, @"RTX\s*[4-9]0[5-9]0"); }

    static int Session(Func<IntPtr, int> body, bool save)
    {
        int r = Fn<Fn0>(0x0150E828)();
        if (r != OK) return r;
        IntPtr s;
        r = Fn<FnOut>(0x0694D52E)(out s);
        if (r != OK) return r;
        try
        {
            r = Fn<Fn1>(0x375DBD6B)(s);
            if (r == OK) r = body(s);
            if (r == OK && save) r = Fn<Fn1>(0xFCBC7E14)(s);
            return r;
        }
        finally { Fn<Fn1>(0xDAD9CFF8)(s); }
    }

    static int Call(Func<IntPtr, int> f, IntPtr buf)
    {
        try { return f(buf); }
        finally { Marshal.FreeHGlobal(buf); }
    }

    static int Resolve(IntPtr s, string exe, out IntPtr prof)
    {
        IntPtr name = Buf(STR, 0, exe, 0), app = Buf(APP_SIZE, 1, null, 0);
        try { return Fn<FnFindApp>(0xEEE566B2)(s, name, out prof, app); }
        finally { Marshal.FreeHGlobal(name); Marshal.FreeHGlobal(app); }
    }

    static int Write(IntPtr s, IntPtr prof, uint id, int value)
    {
        IntPtr set = Buf(SET_SIZE, 1, null, 0);
        Marshal.WriteInt32(set + SET_ID, unchecked((int)id));
        Marshal.WriteInt32(set + SET_VALUE, value);
        return Call(b => Fn<FnSet>(0x8A2CF5F5)(s, prof, b, 0, 0), set);
    }

    public static int Get(string exe, out int apis)
    {
        int value = 0;
        int r = Session(s =>
        {
            IntPtr prof;
            int f = Resolve(s, exe, out prof);
            if (f != OK) return f;
            Func<uint, int> read = id => Call(b =>
            {
                uint unused = 0;
                int g = Fn<FnGet>(0xEA99498D)(s, prof, id, b, ref unused);
                return g == OK ? Marshal.ReadInt32(b + SET_VALUE) : 0;
            }, Buf(SET_SIZE, 1, null, 0));
            value = read(ENABLE) != 0 ? read(ENABLED_APIS) : 0;
            return OK;
        }, false);
        apis = value;
        return r == NO_APP || r == NO_SETTING ? OK : r;
    }

    static int CreateApp(IntPtr s, IntPtr prof, string name) { return Call(b => Fn<Fn2>(0x4347A9DE)(s, prof, b), Buf(APP_SIZE, 1, name, 8)); }
    static int DeleteApp(IntPtr s, IntPtr prof, string name) { return Call(b => Fn<Fn2>(0x2C694BC6)(s, prof, b), Buf(STR, 0, name, 0)); }

    static void DropStale(IntPtr s, IntPtr prof, string exe)
    {
        string name = Path.GetFileName(exe).ToLowerInvariant(), keep = exe.Replace('\\', '/').ToLowerInvariant();
        const int MAX = 64;
        uint count = MAX;
        IntPtr arr = Buf(APP_SIZE * MAX, 0, null, 0);
        try
        {
            for (int i = 0; i < MAX; i++) Marshal.WriteInt32(arr + i * APP_SIZE, APP_SIZE | (1 << 16));
            if (Fn<FnEnum>(0x7FA2173A)(s, prof, 0, ref count, arr) != OK) return;
            var stale = Enumerable.Range(0, (int)count).Select(i => Marshal.PtrToStringUni(arr + i * APP_SIZE + 8))
                .Where(a => a.Contains('/') && a.ToLowerInvariant().EndsWith("/" + name) && a.ToLowerInvariant() != keep).ToList();
            foreach (var a in stale) DeleteApp(s, prof, a);
        }
        finally { Marshal.FreeHGlobal(arr); }
    }

    static int Link(IntPtr s, IntPtr prof, string exe)
    {
        IntPtr cur;
        if (Resolve(s, exe, out cur) == OK && cur == prof) return OK;
        DropStale(s, prof, exe);
        string name = Path.GetFileName(exe).ToLowerInvariant();
        IntPtr owner;
        bool moved = Resolve(s, name, out owner) == OK && owner != prof && DeleteApp(s, owner, name) == OK;
        int r = CreateApp(s, prof, exe);
        if (moved) CreateApp(s, owner, name);
        return r;
    }

    public static int Set(string exe, int apis)
    {
        return Session(s =>
        {
            IntPtr prof = IntPtr.Zero;
            int r = Call(b => Fn<FnFindProf>(0x7E4A9A0B)(s, b, out prof), Buf(STR, 0, PROFILE, 0));
            if (r == NO_PROFILE) r = Call(b => Fn<FnCreateProf>(0xCC176068)(s, b, out prof), Buf(PROF_SIZE, 1, PROFILE, 4));
            if (r == OK) r = Path.IsPathRooted(exe) ? Link(s, prof, exe) : CreateApp(s, prof, exe);
            if (r != OK) return r;
            r = Write(s, prof, ENABLED_APIS, apis);
            if (r == OK) r = Write(s, prof, ENABLE, apis != 0 ? 1 : 0);
            if (r == OK) r = Write(s, prof, VK_PRESENT, 2);
            return r;
        }, true);
    }
}

class Preset
{
    public string Cat, Name; public double[] Vals;
    public Preset(string c, string n, double[] v) { Cat = c; Name = n; Vals = v; }
}

class XH
{
    public bool on;
    public string color = "#39ff88"; public double opacity = 1; public bool smooth;
    public bool lines = true; public double length = 7, thickness = 2, gap = 4, rotation;
    public bool top = true, bottom = true, left = true, right = true;
    public bool dot; public double dotSize = 2; public bool dotSquare = true;
    public bool circle; public double radius = 12, circleThickness = 1.5;
    public bool outline = true; public double outlineWidth = 1; public string outlineColor = "#000000"; public double outlineOpacity = 0.85;
    public string pos = "center"; public double offX, offY, x = -1, y = -1;
}

class SavedXH { public string name; public XH cfg; }

static class Crosshair
{
    static Color Col(string hex, double a)
    {
        Color c; try { c = ColorTranslator.FromHtml(hex); } catch { c = Color.Lime; }
        return Color.FromArgb((int)Math.Round(Math.Max(0, Math.Min(1, a)) * 255), c);
    }

    // Odd-sized square with the aim point at the exact middle pixel.
    public static Bitmap Render(XH x)
    {
        double e = 1;
        if (x.lines) e = Math.Max(e, x.gap + x.length);
        if (x.circle) e = Math.Max(e, x.radius + x.circleThickness);
        if (x.dot) e = Math.Max(e, x.dotSize);
        int half = (int)Math.Ceiling((e + (x.outline ? x.outlineWidth : 0)) * 1.42) + 2;
        var bmp = new Bitmap(half * 2, half * 2, PixelFormat.Format32bppArgb);
        float t = (float)x.thickness, gp = (float)x.gap, len = (float)x.length;
        var rects = new List<RectangleF>();
        if (x.lines && len > 0)
        {
            // aim point is the corner between the four middle pixels: the true center of an even-sized screen
            if (x.right) rects.Add(new RectangleF(gp, -t / 2, len, t));
            if (x.left) rects.Add(new RectangleF(-gp - len, -t / 2, len, t));
            if (x.top) rects.Add(new RectangleF(-t / 2, -gp - len, t, len));
            if (x.bottom) rects.Add(new RectangleF(-t / 2, gp, t, len));
        }
        if (x.outline) Pass(bmp, half, x, rects, Col(x.outlineColor, x.outlineOpacity), (float)x.outlineWidth);
        Pass(bmp, half, x, rects, Col(x.color, x.opacity), 0);
        return bmp;
    }

    static void Pass(Bitmap bmp, int half, XH x, List<RectangleF> rects, Color c, float o)
    {
        float d = (float)x.dotSize;
        var shapes = rects.Select(r => new RectangleF(r.X - o, r.Y - o, r.Width + 2 * o, r.Height + 2 * o)).ToList();
        if (x.dot && x.dotSquare) shapes.Add(new RectangleF(-d / 2 - o, -d / 2 - o, d + 2 * o, d + 2 * o));
        if (shapes.Count > 0) Rects(bmp, half, shapes, x.rotation, c, x.smooth);
        if (x.dot && !x.dotSquare) Ring(bmp, half, double.NegativeInfinity, d / 2 + o, c, true); // hard-edged small discs are squares
        if (x.circle) Ring(bmp, half, x.radius - x.circleThickness / 2 - o, x.radius + x.circleThickness / 2 + o, c, x.smooth);
    }

    // Rotated rects, 4x4 supersampled: sample grid is mirror-symmetric around the aim point, unlike GDI+ antialiasing.
    static void Rects(Bitmap bmp, int half, List<RectangleF> shapes, double rotation, Color c, bool smooth)
    {
        double th = -rotation * Math.PI / 180, cs = Math.Cos(th), sn = Math.Sin(th);
        Func<double, double, bool> hit = (px, py) =>
        {
            double u = px * cs - py * sn, v = px * sn + py * cs;
            return shapes.Any(r => u >= r.Left && u < r.Right && v >= r.Top && v < r.Bottom);
        };
        Paint(bmp, (dx, dy) =>
        {
            if (!smooth) return hit(dx, dy) ? 1 : 0;
            int n = 0;
            for (int a = 0; a < 4; a++) for (int b = 0; b < 4; b++) if (hit(dx + (a - 1.5) / 4, dy + (b - 1.5) / 4)) n++;
            return n / 16.0;
        }, half, c);
    }

    // Annulus rin..rout around the aim point. Symmetric by construction.
    static void Ring(Bitmap bmp, int half, double rin, double rout, Color c, bool smooth)
    {
        Paint(bmp, (dx, dy) =>
        {
            double dist = Math.Sqrt(dx * dx + dy * dy);
            return smooth ? Math.Max(0, Math.Min(1, Math.Min(dist - rin, rout - dist) + 0.5)) : (dist >= rin && dist <= rout ? 1 : 0);
        }, half, c);
    }

    // Composites color c "over" the bitmap with per-pixel coverage, given pixel-center offsets from the aim point.
    static void Paint(Bitmap bmp, Func<double, double, double> coverage, int half, Color c)
    {
        var data = bmp.LockBits(new Rectangle(0, 0, bmp.Width, bmp.Height), ImageLockMode.ReadWrite, PixelFormat.Format32bppArgb);
        var px = new byte[data.Stride * bmp.Height];
        Marshal.Copy(data.Scan0, px, 0, px.Length);
        for (int y = 0; y < bmp.Height; y++)
            for (int i = 0; i < bmp.Width; i++)
            {
                double cov = coverage(i + 0.5 - half, y + 0.5 - half);
                if (cov <= 0) continue;
                int k = y * data.Stride + i * 4;
                double a = c.A / 255.0 * cov, da = px[k + 3] / 255.0, oa = a + da * (1 - a);
                if (oa <= 0) continue;
                px[k] = (byte)Math.Round((c.B * a + px[k] * da * (1 - a)) / oa);
                px[k + 1] = (byte)Math.Round((c.G * a + px[k + 1] * da * (1 - a)) / oa);
                px[k + 2] = (byte)Math.Round((c.R * a + px[k + 2] * da * (1 - a)) / oa);
                px[k + 3] = (byte)Math.Round(oa * 255);
            }
        Marshal.Copy(px, 0, data.Scan0, px.Length);
        bmp.UnlockBits(data);
    }

    public static string PreviewPng(XH x)
    {
        using (var bmp = Render(x)) using (var ms = new MemoryStream())
        {
            bmp.Save(ms, ImageFormat.Png);
            return "data:image/png;base64," + Convert.ToBase64String(ms.ToArray());
        }
    }
}

class Overlay : Form
{
    [StructLayout(LayoutKind.Sequential)] struct PT { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] struct SZ { public int W, H; }
    [StructLayout(LayoutKind.Sequential, Pack = 1)] struct BLEND { public byte Op, Flags, Alpha, Format; }
    [DllImport("user32.dll")] static extern bool UpdateLayeredWindow(IntPtr h, IntPtr dst, ref PT pos, ref SZ size, IntPtr src, ref PT srcPos, int key, ref BLEND b, int flags);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, int flags);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr o);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);

    public Overlay() { FormBorderStyle = FormBorderStyle.None; ShowInTaskbar = false; StartPosition = FormStartPosition.Manual; }
    protected override bool ShowWithoutActivation { get { return true; } }
    protected override CreateParams CreateParams
    {
        get { var cp = base.CreateParams; cp.ExStyle |= 0x80000 | 0x20 | 0x80 | 0x8 | 0x8000000; return cp; } // layered | click-through | toolwindow | topmost | noactivate
    }

    public void SetImage(Bitmap bmp, int left, int top)
    {
        IntPtr screen = GetDC(IntPtr.Zero), mem = CreateCompatibleDC(screen), hbmp = bmp.GetHbitmap(Color.FromArgb(0)), old = SelectObject(mem, hbmp);
        var pos = new PT { X = left, Y = top }; var size = new SZ { W = bmp.Width, H = bmp.Height }; var src = new PT();
        var blend = new BLEND { Op = 0, Flags = 0, Alpha = 255, Format = 1 };
        UpdateLayeredWindow(Handle, screen, ref pos, ref size, mem, ref src, 0, ref blend, 2);
        SelectObject(mem, old); DeleteObject(hbmp); DeleteDC(mem); ReleaseDC(IntPtr.Zero, screen);
    }

    public void KeepOnTop() { SetWindowPos(Handle, (IntPtr)(-1), 0, 0, 0, 0, 0x1 | 0x2 | 0x10); }
}

class Window : Form
{
    [DllImport("user32.dll")] static extern bool ReleaseCapture();
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h, int msg, int w, int l);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr h, int attr, ref int v, int size);

    public Microsoft.Web.WebView2.WinForms.WebView2 Web = new Microsoft.Web.WebView2.WinForms.WebView2();
    const int EDGE = 6;

    public Window()
    {
        Text = "Raven"; BackColor = Color.FromArgb(12, 13, 17);
        StartPosition = FormStartPosition.CenterScreen;
        float k; using (var g = Graphics.FromHwnd(IntPtr.Zero)) k = g.DpiX / 96f;
        var wa = Screen.PrimaryScreen.WorkingArea;
        Size = new Size(Math.Min((int)(1320 * k), wa.Width - 80), Math.Min((int)(860 * k), wa.Height - 80));
        MinimumSize = new Size((int)(940 * k), (int)(600 * k));
        Padding = new Padding(EDGE);
        Web.DefaultBackgroundColor = BackColor; Web.Dock = DockStyle.Fill;
        Controls.Add(Web);
        Resize += (a, b) => Padding = new Padding(WindowState == FormWindowState.Maximized ? 0 : EDGE);
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        int dark = 1, round = 2;
        DwmSetWindowAttribute(Handle, 20, ref dark, 4);
        DwmSetWindowAttribute(Handle, 33, ref round, 4);
    }

    public void Drag() { ReleaseCapture(); SendMessage(Handle, 0xA1, 2, 0); }
    public void ToggleMax() { WindowState = WindowState == FormWindowState.Maximized ? FormWindowState.Normal : FormWindowState.Maximized; }

    protected override void WndProc(ref Message m)
    {
        if (m.Msg == 0x83 && m.WParam != IntPtr.Zero) // WM_NCCALCSIZE: drop the title bar, keep shadow/snap/resize
        {
            if (WindowState == FormWindowState.Maximized)
            {
                int f = GetSystemMetrics(32) + GetSystemMetrics(92); // SIZEFRAME + PADDEDBORDER
                for (int k = 0; k < 4; k++) Marshal.WriteInt32(m.LParam, k * 4, Marshal.ReadInt32(m.LParam, k * 4) + (k < 2 ? f : -f));
            }
            m.Result = IntPtr.Zero; return;
        }
        base.WndProc(ref m);
        if (m.Msg == 0x84 && WindowState != FormWindowState.Maximized) // WM_NCHITTEST: resize from the edge padding
        {
            var p = PointToClient(new Point((short)(m.LParam.ToInt64() & 0xFFFF), (short)((m.LParam.ToInt64() >> 16) & 0xFFFF)));
            bool l = p.X < EDGE, r = p.X >= ClientSize.Width - EDGE, t = p.Y < EDGE, b = p.Y >= ClientSize.Height - EDGE;
            int hit = t && l ? 13 : t && r ? 14 : b && l ? 16 : b && r ? 17 : l ? 10 : r ? 11 : t ? 12 : b ? 15 : 0;
            if (hit != 0) m.Result = (IntPtr)hit;
        }
    }

    protected override CreateParams CreateParams
    {
        get { var cp = base.CreateParams; cp.Style |= 0x00C00000 | 0x00040000 | 0x00020000 | 0x00010000; return cp; } // caption | thickframe | min | max
    }
}

class Host : NativeWindow
{
    public Action<int> Hotkey;
    public Host() { CreateHandle(new CreateParams()); }
    protected override void WndProc(ref Message m)
    {
        if (m.Msg == 0x0312 && Hotkey != null) Hotkey(m.WParam.ToInt32());
        base.WndProc(ref m);
    }
}

static class App
{
    const int N = Gamma.N;
    static readonly string Dir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Raven");
    static readonly string SettingsFile = Path.Combine(Dir, "settings.txt");
    static readonly Color Accent = Color.FromArgb(119, 101, 255);
    const string ICM = @"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ICM";

    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr h, int id, int mods, int vk);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();

    static double[] vals = new double[N];
    static List<Preset> presets = new List<Preset>();
    static int selected = -1;
    static bool active, ok = true, dirty;
    static string status = "";
    static string html;
    static XH xh = new XH();
    static List<SavedXH> xhSaved = new List<SavedXH>();
    static Host host;
    static List<string> hotkeyFails = new List<string>();
    static Overlay overlay;
    static Window win;
    static Icon icon;
    static NotifyIcon tray;
    static JavaScriptSerializer json = new JavaScriptSerializer();

    static void Apply()
    {
        if (!active) { Gamma.Restore(); status = "Inactive"; ok = true; return; }
        int n = Gamma.Apply(vals), total = Screen.AllScreens.Length;
        ok = n == total;
        status = ok ? "Active · " + n + (n == 1 ? " display" : " displays") : "Windows blocked this curve — unlock full range or tone it down";
    }

    static void SetActive(bool on) { active = on; dirty = true; Apply(); tray.Text = "Raven — " + (on ? "on" : "off"); }

    static void Select(int i)
    {
        if (i < 0 || i >= presets.Count) return;
        selected = i; vals = (double[])presets[i].Vals.Clone(); dirty = true; Apply();
    }

    static void UpdateCrosshair()
    {
        if (!xh.on) { if (overlay != null) overlay.Hide(); return; }
        if (overlay == null) overlay = new Overlay();
        if (!overlay.Visible) overlay.Show();
        var sb = Screen.PrimaryScreen.Bounds;
        int cx = xh.pos == "custom" ? (int)xh.x : sb.Left + sb.Width / 2;
        int cy = xh.pos == "custom" ? (int)xh.y : sb.Top + sb.Height / 2;
        using (var bmp = Crosshair.Render(xh)) overlay.SetImage(bmp, cx - bmp.Width / 2, cy - bmp.Height / 2);
        overlay.KeepOnTop();
    }

    static void SetField(XH target, string k, object v)
    {
        var fi = typeof(XH).GetField(k);
        if (fi == null) return;
        fi.SetValue(target, fi.FieldType == typeof(string) ? (object)Convert.ToString(v)
                          : fi.FieldType == typeof(bool) ? (object)Convert.ToBoolean(v)
                          : Convert.ToDouble(v));
    }

    static XH Clone(XH src) { return json.Deserialize<XH>(json.Serialize(src)); }

    static void LoadShape(XH src)
    {
        var keep = xh; xh = Clone(src);
        xh.on = true; xh.pos = keep.pos; xh.offX = keep.offX; xh.offY = keep.offY; xh.x = keep.x; xh.y = keep.y;
    }

    static string Thumbs(Dictionary<string, object> d)
    {
        var list = new List<string>();
        foreach (var o in (IEnumerable)d["items"])
        {
            var t = new XH();
            foreach (var kv in (Dictionary<string, object>)o) SetField(t, kv.Key, kv.Value);
            list.Add(Crosshair.PreviewPng(t));
        }
        return json.Serialize(new { thumbs = list, id = d["id"] });
    }

    static void SetXH(string k, object v)
    {
        SetField(xh, k, v);
        if (k == "pos" && xh.pos == "custom" && xh.x < 0)
        {
            var sb = Screen.PrimaryScreen.Bounds;
            xh.x = sb.Left + sb.Width / 2; xh.y = sb.Top + sb.Height / 2;
        }
    }

    static string CurrentCat() { return selected >= 0 ? presets[selected].Cat : presets.Count > 0 ? presets[0].Cat : "General"; }
    static List<string> Cats() { return presets.Select(p => p.Cat).Distinct().ToList(); }

    static void SelectInCat(int n)
    {
        string cat = CurrentCat();
        var idx = Enumerable.Range(0, presets.Count).Where(i => presets[i].Cat == cat).ToList();
        if (n < idx.Count) Select(idx[n]);
    }

    static void CycleCat(int dir)
    {
        var cats = Cats(); if (cats.Count == 0) return;
        string next = cats[((cats.IndexOf(CurrentCat()) + dir) % cats.Count + cats.Count) % cats.Count];
        Select(presets.FindIndex(p => p.Cat == next));
    }

    static readonly string FlagFile = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), @"Bloxstrap\Modifications\ClientSettings\ClientAppSettings.json");
    static readonly object[][] FlagSets = {
        new object[] { "dpi", "Disable DPI scaling", "Render at full resolution, sharper on high-DPI screens.", new[] { "DFFlagDisableDPIScale", "True" } },
        new object[] { "grass", "Remove grass", "No terrain grass, so prone players can't hide in it.", new[] { "FIntFRMMinGrassDistance", "0", "FIntFRMMaxGrassDistance", "0", "FIntGrassMovementReducedMotionFactor", "0" } },
        new object[] { "tex", "Low textures", "Flat textures make players stand out. More FPS.", new[] { "DFFlagTextureQualityOverrideEnabled", "True", "DFIntTextureQualityOverride", "0" } },
        new object[] { "msaa", "No anti-aliasing", "Sharper distant edges. More FPS.", new[] { "FIntDebugForceMSAASamples", "0" } },
        new object[] { "csg", "Low detail unions", "Low-detail CSG parts at all distances. More FPS on big maps.", new[] { "DFIntCSGLevelOfDetailSwitchingDistance", "0", "DFIntCSGLevelOfDetailSwitchingDistanceL12", "0", "DFIntCSGLevelOfDetailSwitchingDistanceL23", "0", "DFIntCSGLevelOfDetailSwitchingDistanceL34", "0" } },
        new object[] { "quality", "Force lowest quality", "Lowest graphics level, less fog and shadows. Max FPS.", new[] { "DFIntDebugFRMQualityLevelOverride", "1" } },
        new object[] { "voxel", "Pause voxel lighting", "Freezes voxel light and shadow updates. Effect varies by game.", new[] { "DFFlagDebugPauseVoxelizer", "True" } },
        new object[] { "sky", "Gray sky", "Replaces the skybox with flat gray.", new[] { "FFlagDebugSkyGray", "True" } },
    };

    static Dictionary<string, object> ReadFlags()
    {
        try { return json.Deserialize<Dictionary<string, object>>(File.ReadAllText(FlagFile)) ?? new Dictionary<string, object>(); }
        catch { return new Dictionary<string, object>(); }
    }

    static object Flags()
    {
        var cur = ReadFlags();
        return FlagSets.Select(f => {
            var kv = (string[])f[3]; bool on = true;
            for (int i = 0; i < kv.Length; i += 2) { object v; if (!cur.TryGetValue(kv[i], out v) || Convert.ToString(v) != kv[i + 1]) on = false; }
            return new { id = f[0], name = f[1], desc = f[2], on };
        }).ToArray();
    }

    static void SetFlag(string id, bool on)
    {
        var f = FlagSets.FirstOrDefault(x => (string)x[0] == id); if (f == null) return;
        var cur = ReadFlags(); var kv = (string[])f[3];
        for (int i = 0; i < kv.Length; i += 2) { if (on) cur[kv[i]] = kv[i + 1]; else cur.Remove(kv[i]); }
        Directory.CreateDirectory(Path.GetDirectoryName(FlagFile));
        File.WriteAllText(FlagFile, "{\r\n" + string.Join(",\r\n", cur.Select(p => "  " + json.Serialize(p.Key) + ": " + json.Serialize(p.Value))) + "\r\n}");
    }

    public static string LatestRoblox()
    {
        foreach (var p in Process.GetProcessesByName("RobloxPlayerBeta"))
            try { return p.MainModule.FileName; } catch { }
        string local = Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
        var roots = Directory.GetDirectories(local).Concat(new[] { Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86), "Roblox") });
        string best = null; DateTime when = DateTime.MinValue;
        foreach (var root in roots)
        {
            string versions = Path.Combine(root, "Versions");
            if (!Directory.Exists(versions)) continue;
            foreach (var dir in Directory.GetDirectories(versions))
            {
                string exe = Path.Combine(dir, "RobloxPlayerBeta.exe");
                if (!File.Exists(exe)) continue;
                DateTime t = Directory.GetCreationTimeUtc(dir);
                if (t > when) { when = t; best = exe; }
            }
        }
        return best ?? "robloxplayerbeta.exe";
    }

    static readonly string gpu = Nv.Gpu();
    static readonly bool smoothCapable = Nv.Capable(gpu);
    static bool smoothOn, smoothWant;
    static string smoothError = "", robloxSeen;
    static readonly List<FileSystemWatcher> robloxWatchers = new List<FileSystemWatcher>(); // kept alive: a collected watcher stops firing

    static void ReadSmooth()
    {
        if (!smoothCapable) return;
        try { int apis; if (Nv.Get(LatestRoblox(), out apis) == Nv.OK) smoothOn = apis != 0; }
        catch (Exception ex) { smoothError = ex.Message; }
    }

    static void WatchRoblox()
    {
        if (!smoothCapable || !smoothWant) return;
        string exe = LatestRoblox();
        if (exe == robloxSeen) return;
        robloxSeen = exe;
        ReadSmooth();
        if (!smoothOn) { SetSmooth(true); PushState(); }
    }

    static void SetSmooth(bool on)
    {
        if (!smoothCapable) return;
        smoothWant = on; dirty = true;
        try
        {
            var p = Process.Start(new ProcessStartInfo(Application.ExecutablePath, "--smooth " + (on ? Nv.ALL_APIS : 0)) { Verb = "runas", UseShellExecute = true });
            p.WaitForExit();
            smoothError = p.ExitCode == Nv.OK ? "" : "NVIDIA driver refused the change (code " + p.ExitCode + ")";
        }
        catch (System.ComponentModel.Win32Exception) { smoothError = "Admin permission is needed to change driver settings"; }
        ReadSmooth();
    }

    static object Smooth()
    {
        string note = !smoothCapable ? "Needs an NVIDIA RTX 40 or 50 series GPU" + (gpu != null ? " (found " + gpu + ")" : "") + "."
                    : smoothError != "" ? smoothError
                    : "Driver frame generation for Roblox only, any version or bootstrapper. Restart Roblox to apply.";
        return new { capable = smoothCapable, on = smoothOn, note, error = smoothError != "", exe = robloxSeen ?? LatestRoblox() };
    }

    static string State()
    {
        var curve = new double[3][];
        for (int ch = 0; ch < 3; ch++) { curve[ch] = new double[65]; for (int i = 0; i <= 64; i++) curve[ch][i] = Math.Round(Gamma.Map(i / 64.0, vals, ch), 4); }
        bool modified = selected >= 0 && !presets[selected].Vals.SequenceEqual(vals);
        return json.Serialize(new { active, ok, status, vals, selected, modified, curve, presets = presets.Select(p => new { cat = p.Cat, name = p.Name }).ToArray(),
            xh, xhPreview = Crosshair.PreviewPng(xh), xhSaved, gammaUnlocked = GammaUnlocked(), hotkeyFails, flags = Flags(), smooth = Smooth(), version = VERSION, update, updateStatus, updatesOn = REPO != "", screen = new { w = Screen.PrimaryScreen.Bounds.Width, h = Screen.PrimaryScreen.Bounds.Height } });
    }

    static string Api(string body)
    {
        if (body != "{}")
        {
            var d = json.Deserialize<Dictionary<string, object>>(body);
            switch ((string)d["cmd"])
            {
                case "set":
                    int i = Convert.ToInt32(d["i"]);
                    if (i >= 0 && i < N) vals[i] = Math.Max(-1, Math.Min(1, Convert.ToDouble(d["v"])));
                    dirty = true; Apply(); break;
                case "reset":
                    foreach (var o in (IEnumerable)d["idx"]) { int k = Convert.ToInt32(o); if (k >= 0 && k < N) vals[k] = 0; }
                    dirty = true; Apply(); break;
                case "active": SetActive(Convert.ToBoolean(d["on"])); break;
                case "select": Select(Convert.ToInt32(d["index"])); break;
                case "save":
                    string name = ((string)d["name"]).Replace("|", "").Trim();
                    string cat = (d.ContainsKey("cat") ? (string)d["cat"] : "").Replace("|", "").Trim();
                    if (name == "") break;
                    if (cat == "") cat = "General";
                    int at = presets.FindIndex(p => p.Cat == cat && p.Name == name);
                    if (at < 0)
                    {
                        at = presets.FindLastIndex(p => p.Cat == cat) + 1;
                        if (at == 0) at = presets.Count;
                        presets.Insert(at, new Preset(cat, name, null));
                    }
                    presets[at].Vals = (double[])vals.Clone(); selected = at; Save(); break;
                case "delete":
                    int del = Convert.ToInt32(d["index"]);
                    if (del >= 0 && del < presets.Count) { presets.RemoveAt(del); selected = -1; Save(); }
                    break;
                case "xh": SetXH((string)d["k"], d["v"]); dirty = true; UpdateCrosshair(); break;
                case "xhset":
                    foreach (var kv in (Dictionary<string, object>)d["v"]) SetXH(kv.Key, kv.Value);
                    dirty = true; UpdateCrosshair(); break;
                case "thumbs": return Thumbs(d);
                case "xhsave":
                    string xn = ((string)d["name"]).Replace("|", "").Trim();
                    if (xn == "") break;
                    int xi = xhSaved.FindIndex(s => s.name == xn);
                    var entry = new SavedXH { name = xn, cfg = Clone(xh) };
                    if (xi >= 0) xhSaved[xi] = entry; else xhSaved.Add(entry);
                    Save(); break;
                case "xhdel":
                    int xd = Convert.ToInt32(d["index"]);
                    if (xd >= 0 && xd < xhSaved.Count) { xhSaved.RemoveAt(xd); Save(); }
                    break;
                case "xhload":
                    int xl = Convert.ToInt32(d["index"]);
                    if (xl >= 0 && xl < xhSaved.Count) { LoadShape(xhSaved[xl].cfg); dirty = true; UpdateCrosshair(); }
                    break;
                case "unlock": Unlock(); break;
                case "flag": SetFlag((string)d["id"], Convert.ToBoolean(d["on"])); break;
                case "smooth": SetSmooth(Convert.ToBoolean(d["on"])); break;
                case "checkupdate": CheckUpdate(true); break;
                case "update": InstallUpdate(); break;
                case "smoothrefresh": robloxSeen = LatestRoblox(); if (smoothWant) SetSmooth(true); else ReadSmooth(); break;
                case "quit": Application.Exit(); break;
                case "drag": if (win != null) win.Drag(); return null;
                case "max": if (win != null) win.ToggleMax(); return null;
                case "min": if (win != null) win.WindowState = FormWindowState.Minimized; return null;
                case "close": if (win != null) win.BeginInvoke(new Action(win.Close)); return null;
            }
        }
        return State();
    }

    // Window is destroyed on close so the WebView2 processes don't sit in RAM while you game.
    static async void ShowUI()
    {
        if (win != null) { win.Show(); if (win.WindowState == FormWindowState.Minimized) win.WindowState = FormWindowState.Normal; win.Activate(); return; }
        var w = win = new Window { Icon = icon };
        w.FormClosed += (a, b) => { if (win == w) win = null; };
        w.Show();
        try
        {
            var env = await Microsoft.Web.WebView2.Core.CoreWebView2Environment.CreateAsync(null, Path.Combine(Dir, "webview"));
            await w.Web.EnsureCoreWebView2Async(env);
        }
        catch (Exception ex)
        {
            MessageBox.Show("Couldn't start WebView2: " + ex.Message, "Raven"); w.Close(); return;
        }
        var s = w.Web.CoreWebView2.Settings;
        s.AreDefaultContextMenusEnabled = false; s.AreDevToolsEnabled = false; s.IsZoomControlEnabled = false;
        s.IsStatusBarEnabled = false; s.AreBrowserAcceleratorKeysEnabled = false;
        w.Web.CoreWebView2.WebMessageReceived += (a, e) =>
        {
            string reply = Api(e.WebMessageAsJson);
            if (reply != null && win == w && !w.IsDisposed) w.Web.CoreWebView2.PostWebMessageAsJson(reply);
        };
        w.Web.CoreWebView2.NavigateToString(html);
    }

    public const string VERSION = "1.0.0";
    static readonly string REPO = ""; // GitHub "owner/repo" whose releases carry Raven.exe; empty = updater off
    static SynchronizationContext uiCtx;
    static string updateUrl, updateStatus = "";
    static object update;

    static void OnUi(Action a) { uiCtx.Post(_ => { a(); PushState(); }, null); }

    static WebClient Web() { var w = new WebClient(); w.Headers["User-Agent"] = "Raven-Updater"; return w; }

    static void CheckUpdate(bool manual)
    {
        if (REPO == "") { if (manual) updateStatus = "Updates aren't set up yet"; return; }
        if (manual) updateStatus = "Checking…";
        ThreadPool.QueueUserWorkItem(_ =>
        {
            string status = "", url = null; object found = null;
            try
            {
                ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
                using (var w = Web())
                {
                    var rel = json.Deserialize<Dictionary<string, object>>(w.DownloadString("https://api.github.com/repos/" + REPO + "/releases/latest"));
                    string tag = Convert.ToString(rel["tag_name"]).TrimStart('v', 'V');
                    var exe = ((IEnumerable)rel["assets"]).Cast<Dictionary<string, object>>()
                        .FirstOrDefault(a => Convert.ToString(a["name"]).EndsWith(".exe", StringComparison.OrdinalIgnoreCase));
                    if (exe != null && new Version(tag) > new Version(VERSION))
                    {
                        url = Convert.ToString(exe["browser_download_url"]);
                        found = new { version = tag, notes = Convert.ToString(rel["body"] ?? "") };
                    }
                    else status = "You're on the latest version";
                }
            }
            catch (Exception ex) { status = "Couldn't check for updates: " + ex.Message; }
            OnUi(() => { update = found; updateUrl = url; if (manual || found != null) updateStatus = status; });
        });
    }

    static void InstallUpdate()
    {
        if (updateUrl == null) return;
        updateStatus = "Downloading update…";
        string exe = Application.ExecutablePath, tmp = exe + ".new", old = exe + ".old", url = updateUrl;
        ThreadPool.QueueUserWorkItem(_ =>
        {
            try { using (var w = Web()) w.DownloadFile(url, tmp); }
            catch (Exception ex) { OnUi(() => updateStatus = "Download failed: " + ex.Message); return; }
            OnUi(() =>
            {
                try
                {
                    File.Delete(old);
                    File.Move(exe, old);
                    try { File.Move(tmp, exe); } catch { File.Move(old, exe); throw; }
                    Process.Start(exe, "--updated");
                    Application.Exit();
                }
                catch (Exception ex) { updateStatus = "Install failed: " + ex.Message; }
            });
        });
    }

    static void PushState()
    {
        if (win != null && win.Web.CoreWebView2 != null) win.Web.CoreWebView2.PostWebMessageAsJson(State());
    }

    static bool GammaUnlocked()
    {
        try { return Convert.ToInt32(Microsoft.Win32.Registry.GetValue(@"HKEY_LOCAL_MACHINE\" + ICM, "GdiIcmGammaRange", 0)) == 256; }
        catch { return false; }
    }

    static void Unlock()
    {
        try
        {
            Process.Start(new ProcessStartInfo("reg", "add \"HKLM\\" + ICM + "\" /v GdiIcmGammaRange /t REG_DWORD /d 256 /f") { Verb = "runas", UseShellExecute = true, WindowStyle = ProcessWindowStyle.Hidden }).WaitForExit();
            MessageBox.Show("Done. Sign out or restart Windows once for the full range to take effect.", "Raven");
        }
        catch (Exception ex) { MessageBox.Show("Not changed: " + ex.Message, "Raven"); }
    }

    static string Join(double[] v) { return string.Join(",", v.Select(x => x.ToString("0.##", CultureInfo.InvariantCulture))); }
    static double[] Split(string s)
    {
        var v = new double[N]; var parts = s.Split(',');
        for (int i = 0; i < N && i < parts.Length; i++) double.TryParse(parts[i], NumberStyles.Float, CultureInfo.InvariantCulture, out v[i]);
        return v;
    }
    static double[] P(params double[] kv) { var v = new double[N]; for (int i = 0; i < kv.Length; i += 2) v[(int)kv[i]] = kv[i + 1]; return v; }

    static void Load()
    {
        active = true;
        if (File.Exists(SettingsFile))
        {
            foreach (var line in File.ReadAllLines(SettingsFile))
            {
                var f = line.Split('|'); if (f.Length < 2) continue;
                if (f[0] == "@active") active = f[1] == "1";
                else if (f[0] == "@current") vals = Split(f[1]);
                else if (f[0] == "@selected") int.TryParse(f[1], out selected);
                else if (f[0] == "@smooth") smoothWant = f[1] == "1";
                else if (f[0] == "@xhair") { try { xh = json.Deserialize<XH>(f[1]) ?? new XH(); } catch { } }
                else if (f[0] == "@xhsaved") { try { xhSaved = json.Deserialize<List<SavedXH>>(f[1]) ?? new List<SavedXH>(); } catch { } }
                else if (f.Length == 2) presets.Add(new Preset("General", f[0], Split(f[1])));
                else presets.Add(new Preset(f[0], f[1], Split(f[2])));
            }
            if (selected >= presets.Count) selected = -1;
        }
        else
        {
            presets.Add(new Preset("General", "Default", new double[N]));
            presets.Add(new Preset("General", "Dark Boost", P(3, .5, 4, .7, 6, .3, 1, .1)));
            presets.Add(new Preset("General", "Dark Lift", P(13, .75, 5, -.25, 1, .1)));
            presets.Add(new Preset("General", "Pitch Black", P(13, 1, 5, -.3, 1, .15)));
            presets.Add(new Preset("General", "Bright", P(0, .3, 3, .3, 2, .2)));
            presets.Add(new Preset("General", "Crisp", P(1, .3, 4, .4, 5, -.3)));
            presets.Add(new Preset("General", "Warm", P(8, .4)));
            presets.Add(new Preset("General", "Cool", P(8, -.4)));
            selected = 1; vals = (double[])presets[1].Vals.Clone();
        }
    }

    static void Save()
    {
        Directory.CreateDirectory(Dir);
        var lines = new List<string> { "@active|" + (active ? "1" : "0"), "@current|" + Join(vals), "@selected|" + selected, "@smooth|" + (smoothWant ? "1" : "0"),"@xhair|" + json.Serialize(xh), "@xhsaved|" + json.Serialize(xhSaved) };
        lines.AddRange(presets.Select(p => p.Cat + "|" + p.Name + "|" + Join(p.Vals)));
        File.WriteAllLines(SettingsFile, lines);
        dirty = false;
    }

    static Icon MakeIcon()
    {
        var bmp = new Bitmap(32, 32);
        using (var g = Graphics.FromImage(bmp))
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            var head = new[] { 3, 27, 8, 13, 14, 7, 20, 4, 27, 5, 38, 9, 29, 12, 25, 20, 18, 25, 14, 29, 12, 26, 7, 30, 6, 26 };
            var pts = Enumerable.Range(0, head.Length / 2).Select(i => new PointF(head[i * 2] * 0.8f, head[i * 2 + 1] * 0.8f + 2)).ToArray();
            using (var b = new SolidBrush(Color.FromArgb(29, 32, 39))) g.FillPolygon(b, pts);
            using (var p = new Pen(Accent, 2) { LineJoin = LineJoin.Round }) g.DrawPolygon(p, pts);
            using (var b = new SolidBrush(Accent)) g.FillEllipse(b, 15, 7, 5, 5);
        }
        return Icon.FromHandle(bmp.GetHicon());
    }

    static void Hotkey(int id)
    {
        if (id == 1) SetActive(!active);
        else if (id == 2 || id == 3)
        {
            vals[3] = Math.Round(Math.Max(-1, Math.Min(1, vals[3] + (id == 2 ? 0.1 : -0.1))), 2);
            dirty = true; if (!active) SetActive(true); else Apply();
        }
        else if (id == 4 || id == 5) { CycleCat(id == 4 ? -1 : 1); if (!active) SetActive(true); }
        else if (id == 6) { xh.on = !xh.on; dirty = true; UpdateCrosshair(); }
        else if (id > 10) { SelectInCat(id - 11); if (!active) SetActive(true); }
        PushState();
    }

    // WebView2's native loader can't load from memory, so it's unpacked next to the settings once.
    static void ExtractLoader()
    {
        string dir = Path.Combine(Dir, "runtime"), path = Path.Combine(dir, "WebView2Loader.dll");
        using (var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("WebView2Loader.dll"))
        {
            if (!File.Exists(path) || new FileInfo(path).Length != s.Length)
            {
                Directory.CreateDirectory(dir);
                using (var f = File.Create(path)) s.CopyTo(f);
            }
        }
        Microsoft.Web.WebView2.Core.CoreWebView2Environment.SetLoaderDllFolderPath(dir);
    }

    public static void Run()
    {
        Directory.CreateDirectory(Dir);
        ExtractLoader();
        bool fresh;
        var showSignal = new EventWaitHandle(false, EventResetMode.AutoReset, "RavenShow");
        using (var single = new Mutex(true, "RavenSingleInstance", out fresh))
        {
            if (!fresh && Environment.GetCommandLineArgs().Contains("--updated"))
                try { fresh = single.WaitOne(15000); } catch (AbandonedMutexException) { fresh = true; }
            if (!fresh) { showSignal.Set(); return; }
            try { File.Delete(Application.ExecutablePath + ".old"); } catch { }

            using (var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("ui.html"))
                html = new StreamReader(s).ReadToEnd();

            SetProcessDPIAware();
            Application.EnableVisualStyles();
            var ui = uiCtx = new WindowsFormsSynchronizationContext();
            SynchronizationContext.SetSynchronizationContext(ui);
            new Thread(() => { while (showSignal.WaitOne()) ui.Post(_ => ShowUI(), null); }) { IsBackground = true }.Start();

            icon = MakeIcon();
            tray = new NotifyIcon { Icon = icon, Visible = true, Text = "Raven" };
            tray.DoubleClick += (a, b) => ShowUI();
            tray.ContextMenu = new ContextMenu(new[] {
                new MenuItem("Open Raven", (a, b) => ShowUI()),
                new MenuItem("Toggle on/off   Ctrl+Alt+N", (a, b) => { SetActive(!active); PushState(); }),
                new MenuItem("-"),
                new MenuItem("Exit", (a, b) => Application.Exit()) });

            host = new Host { Hotkey = Hotkey }; // static field: a local NativeWindow gets garbage-collected and hotkeys die
            const int MOD = 0x1 | 0x2 | 0x4000; // Alt | Ctrl | NoRepeat
            Action<int, int, Keys, string> reg = (id, mods, key, name) => { if (!RegisterHotKey(host.Handle, id, mods, (int)key)) hotkeyFails.Add(name); };
            reg(1, MOD, Keys.N, "Ctrl+Alt+N");
            reg(2, 0x1 | 0x2, Keys.Up, "Ctrl+Alt+Up");
            reg(3, 0x1 | 0x2, Keys.Down, "Ctrl+Alt+Down");
            reg(4, MOD, Keys.PageUp, "Ctrl+Alt+PgUp");
            reg(5, MOD, Keys.PageDown, "Ctrl+Alt+PgDn");
            reg(6, MOD, Keys.C, "Ctrl+Alt+C");
            for (int i = 1; i <= 9; i++) reg(10 + i, MOD, Keys.D0 + i, "Ctrl+Alt+" + i);

            Load();
            ReadSmooth();
            if (smoothOn) smoothWant = true;
            SetActive(active);
            UpdateCrosshair();
            var reapply = new System.Windows.Forms.Timer { Interval = 2000 };
            var sync = new Control(); sync.CreateControl();
            WatchRoblox();
            foreach (string versions in Directory.GetDirectories(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)).Select(d => Path.Combine(d, "Versions")).Where(Directory.Exists))
            {
                var w = new FileSystemWatcher(versions, "RobloxPlayerBeta.exe") { IncludeSubdirectories = true, SynchronizingObject = sync };
                w.Created += (a, b) => WatchRoblox();
                w.Renamed += (a, b) => WatchRoblox();
                w.EnableRaisingEvents = true;
                robloxWatchers.Add(w);
            }
            reapply.Tick += (a, b) => { if (active) Apply(); if (dirty) Save(); if (overlay != null && overlay.Visible) overlay.KeepOnTop(); };
            reapply.Start();

            Application.ApplicationExit += (a, b) => { Save(); Gamma.Restore(); tray.Visible = false; };
            ShowUI();
            CheckUpdate(false);
            Application.Run();
        }
    }
}

// Separate entry class so the embedded-DLL resolver is hooked before any WebView2 type is touched.
static class Program
{
    public static readonly string CrashLog = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Raven", "crash.txt");

    public static void Crash(Exception ex)
    {
        try { Gamma.Restore(); } catch { }
        try { Directory.CreateDirectory(Path.GetDirectoryName(CrashLog)); File.WriteAllText(CrashLog, DateTime.Now + "\r\n" + ex); } catch { }
        MessageBox.Show("Raven hit an error and has to close:\n\n" + ex.Message + "\n\nDetails saved to:\n" + CrashLog, "Raven", MessageBoxButtons.OK, MessageBoxIcon.Error);
    }

    [STAThread]
    static int Main(string[] args)
    {
        AppDomain.CurrentDomain.AssemblyResolve += (s, e) =>
        {
            using (var st = Assembly.GetExecutingAssembly().GetManifestResourceStream(new AssemblyName(e.Name).Name + ".dll"))
            {
                if (st == null) return null;
                var b = new byte[st.Length]; st.Read(b, 0, b.Length);
                return Assembly.Load(b);
            }
        };
        if (args.Length == 2 && args[0] == "--smooth")
        {
            try { return Nv.Set(App.LatestRoblox(), int.Parse(args[1])); }
            catch { return -1; }
        }
        AppDomain.CurrentDomain.UnhandledException += (s, e) => Crash(e.ExceptionObject as Exception ?? new Exception("Unknown error"));
        Application.ThreadException += (s, e) => { Crash(e.Exception); Application.Exit(); };
        Application.SetUnhandledExceptionMode(UnhandledExceptionMode.CatchException);
        try { App.Run(); }
        catch (Exception ex) { Crash(ex); }
        return 0;
    }
}
