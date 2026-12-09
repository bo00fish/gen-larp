using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Media;
using System.Windows.Threading;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.Wpf;

internal sealed class ForgeDesktop : Window
{
    private const string OfflinePage = "https://forge.local/index.html";
    private const string SelectedFilePrefix = "https://forge-file.local/selected/";
    private const string SelectionHeaders = "Access-Control-Allow-Origin: https://forge.local\r\nCache-Control: no-store";

    private readonly string root;
    private readonly string launcherDir;
    private readonly string releaseDir;
    private readonly string genesisExe;
    private readonly string larp124Dir;
    private readonly string larp124Exe;
    private readonly string runtimeDir;
    private readonly string cacheDir;
    private readonly string dataDir;
    private readonly string settingsIniPath;
    private readonly string settingsBackupPath;
    private readonly string optionsIniPath;
    private readonly string launcherStatePath;
    private readonly string logsDir;
    private readonly string studyDir;
    private readonly string arabicInstallerExe;

    private readonly WebView2 view = new WebView2();
    private readonly JavaScriptSerializer json = new JavaScriptSerializer { MaxJsonLength = 8 * 1024 * 1024 };
    private ForgeSoundtrack soundtrack;
    private Button returnToMenu;
    private IntPtr gameSurface;
    private DispatcherTimer hotkeyTimer;

    private string selectedPath;
    private string selectionToken;
    private string inspectedPath;
    private string launchPath;
    private int launchRequest;
    private bool closed;
    private bool fullscreen;
    private bool fullscreenBeforeGame;
    private bool arabicUi;
    private bool playing;
    private bool closeAfterPlayback;
    private CancellationTokenSource playCts;
    private Process activeProcess;
    private WindowState previousWindowState;
    private Rect previousWindowBounds;

    [STAThread]
    public static int Main(string[] args)
    {
        if (args.Length >= 1 && args[0] == "--check")
        {
            return RunSelfCheck();
        }
        try
        {
            return new Application().Run(new ForgeDesktop());
        }
        catch (Exception e)
        {
            // GEN-LARP: a launcher that fails to start says why instead of closing silently.
            string log = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "launcher-crash.txt");
            try { File.WriteAllText(log, DateTime.Now.ToString("s") + Environment.NewLine + e, new UTF8Encoding(false)); } catch { }
            MessageBox.Show("GEN-LARP could not start:" + Environment.NewLine + Environment.NewLine + e.Message + Environment.NewLine + Environment.NewLine + "Details: " + log,
                "GEN-LARP", MessageBoxButton.OK, MessageBoxImage.Error);
            return 3;
        }
    }

    // GEN-LARP: finds a folder beside this one or beside any parent folder.
    private static string FindUp(string start, string name)
    {
        for (var d = new DirectoryInfo(start); d != null; d = d.Parent)
        {
            string p = Path.Combine(d.FullName, name);
            if (Directory.Exists(p) || File.Exists(p)) return p;
        }
        return Path.Combine(start, name);
    }

    private static int RunSelfCheck()
    {
        string baseDir = AppDomain.CurrentDomain.BaseDirectory;
        string launcher = Path.Combine(baseDir, "launcher");
        string engine = Path.Combine(baseDir, "gen-larp-engine.exe");
        string sigPath = Path.Combine(launcher, "startup-signature.svg");
        string htmlPath = Path.Combine(launcher, "index.html");
        string settingsPath = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "GEN-LARP", "data", "7952987A", "settings.ini");

        bool ok = File.Exists(engine) && File.Exists(htmlPath) && File.Exists(sigPath);
        if (File.Exists(htmlPath))
        {
            string html = File.ReadAllText(htmlPath, Encoding.UTF8);
            if (html.IndexOf("Zain", StringComparison.OrdinalIgnoreCase) >= 0) ok = false;
        }
        if (File.Exists(settingsPath))
        {
            byte[] raw = File.ReadAllBytes(settingsPath);
            bool hasBom = raw.Length >= 3 && raw[0] == 0xEF && raw[1] == 0xBB && raw[2] == 0xBF;
            if (hasBom) ok = false;
        }
        return ok ? 0 : 1;
    }

    private ForgeDesktop()
    {
        root = AppDomain.CurrentDomain.BaseDirectory;
        launcherDir = Directory.Exists(Path.Combine(root, "launcher")) ? Path.Combine(root, "launcher") : root;
        releaseDir = root;
        genesisExe = Path.Combine(releaseDir, "gen-larp-engine.exe");
        runtimeDir = root;
        larp124Dir = Path.Combine(runtimeDir, "larp-v124", "bin");
        larp124Exe = Path.Combine(larp124Dir, "larp.exe");
        cacheDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "GEN-LARP", "cache");
        dataDir = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "GEN-LARP", "data");
        settingsIniPath = Path.Combine(dataDir, "7952987A", "settings.ini");
        settingsBackupPath = Path.Combine(dataDir, "7952987A", "settings.ini.high-backup");
        optionsIniPath = Path.Combine(root, "options.ini");
        launcherStatePath = Path.Combine(launcherDir, "launcher-state.json");
        logsDir = Path.Combine(root, "logs");
        studyDir = Path.Combine(root, "study");
        arabicInstallerExe = Path.Combine(FindUp(root, "Grand Theft Auto VI - تعريب"), "معراب - تثبيت تعريب GTA VI.exe");

        Title = "GEN-LARP";
        Width = 1440;
        Height = 920;
        MinWidth = 680;
        MinHeight = 560;
        WindowStartupLocation = WindowStartupLocation.CenterScreen;
        Background = new SolidColorBrush(Color.FromRgb(24, 14, 34));

        var container = new Grid();
        container.Children.Add(view);
        returnToMenu = new Button
        {
            Content = "Return to Forge (Alt+F10)",
            Height = 28,
            Margin = new Thickness(10, 4, 10, 4),
            Padding = new Thickness(12, 0, 12, 0),
            Background = new SolidColorBrush(Color.FromRgb(248, 237, 248)),
            Foreground = new SolidColorBrush(Color.FromRgb(57, 29, 72)),
            FontWeight = FontWeights.Bold,
            ToolTip = "Alt+F10",
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Top,
            Visibility = Visibility.Collapsed
        };
        returnToMenu.Click += delegate { StopActiveProcess(); };
        container.Children.Add(returnToMenu);
        Content = container;

        SizeChanged += delegate { ResizeGameSurface(); };
        Closing += delegate(object sender, System.ComponentModel.CancelEventArgs e)
        {
            if (!playing) return;
            e.Cancel = true;
            closeAfterPlayback = true;
            StopActiveProcess();
        };
        Loaded += OpenMenu;
        Closed += delegate
        {
            closed = true;
            StopActiveProcess();
            DestroyGameSurface();
            if (soundtrack != null) soundtrack.Dispose();
            view.Dispose();
        };
    }

    private async void OpenMenu(object sender, RoutedEventArgs args)
    {
        Loaded -= OpenMenu;
        try
        {
            if (!File.Exists(Path.Combine(launcherDir, "index.html")))
                throw new FileNotFoundException("Launcher files missing in " + launcherDir);

            string profile = Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "GEN-LARP", "WebView");
            var environment = await CoreWebView2Environment.CreateAsync(null, profile);
            if (closed) return;
            await view.EnsureCoreWebView2Async(environment);
            if (closed) return;

            var core = view.CoreWebView2;
            core.Settings.IsStatusBarEnabled = false;
            core.Settings.AreDefaultContextMenusEnabled = false;
            core.SetVirtualHostNameToFolderMapping(
                "forge.local", launcherDir, CoreWebView2HostResourceAccessKind.Deny);
            core.AddWebResourceRequestedFilter(SelectedFilePrefix + "*",
                CoreWebView2WebResourceContext.All, CoreWebView2WebResourceRequestSourceKinds.Document);
            core.WebResourceRequested += (_, req) => ServeSelection(core, req);
            core.NewWindowRequested += (_, req) => { req.Handled = true; };
            core.NavigationStarting += (_, req) => { req.Cancel = req.Uri != OfflinePage; };
            core.WebMessageReceived += async (_, req) => await HandleWebMessage(core, req);
            core.NavigationCompleted += (_, nav) =>
            {
                if (!closed && nav.IsSuccess)
                {
                    SendSettingsState(core, null);
                    if (selectedPath == null) RestoreOrAutoSelectGameFolder(core);
                }
            };
            core.Navigate(OfflinePage);
        }
        catch (Exception ex)
        {
            if (closed) return;
            MessageBox.Show(this, "Vice City Forge could not load: " + ex.Message,
                Title, MessageBoxButton.OK, MessageBoxImage.Error);
            Close();
        }
    }

    private async Task HandleWebMessage(CoreWebView2 core, CoreWebView2WebMessageReceivedEventArgs request)
    {
        if (request.Source != OfflinePage) return;
        string cmd;
        try { cmd = request.TryGetWebMessageAsString(); }
        catch (ArgumentException) { return; }

        if (cmd == "fullscreen:on") SetFullscreen(true);
        else if (cmd == "fullscreen:off") SetFullscreen(false);
        else if (cmd == "language:ar" || cmd == "language:en")
        {
            arabicUi = cmd == "language:ar";
            returnToMenu.Content = arabicUi ? "الرجوع إلى Forge (Alt+F10)" : "Return to Forge (Alt+F10)";
        }
        else if (cmd == "menu-music:muted" || cmd == "menu-music:audible") SetMenuMusic(core, cmd == "menu-music:muted");
        else if (cmd == "settings:load") SendSettingsState(core, null);
        else if (cmd == "settings:restore-saved") RestoreSavedSettings(core);
        else if (cmd.StartsWith("settings:save:", StringComparison.Ordinal))
        {
            SaveSettingsPayload(cmd.Substring("settings:save:".Length));
            core.PostWebMessageAsString("settings:saved");
        }
        else if (cmd == "game:choose") ChooseGame(core);
        else if (cmd.StartsWith("game:inspect:", StringComparison.Ordinal))
        {
            string[] fields = cmd.Split(':');
            int reqId;
            if ((fields.Length != 3 && fields.Length != 4) || !int.TryParse(fields[2], out reqId)) return;
            var file = fields.Length == 3 && request.AdditionalObjects.Count == 1
                ? request.AdditionalObjects[0] as CoreWebView2File : null;
            string path = fields.Length == 4 && fields[3] == selectionToken
                ? selectedPath : file == null ? null : file.Path;
            await CheckGameSelection(core, reqId, path);
        }
        else if (cmd == "game:recheck:" + launchRequest && !playing)
        {
            await CheckGameSelection(core, launchRequest, inspectedPath);
        }
        else if (cmd.StartsWith("game:run:", StringComparison.Ordinal))
        {
            await RunGameAsync(core, cmd.Substring("game:run:".Length));
        }
        else if (cmd == "game:stop") StopActiveProcess();
        else if (cmd == "diagnostics:open-latest-log") OpenFileIfExists(Path.Combine(logsDir, "play.log"));
        else if (cmd == "diagnostics:open-run-report") OpenFileIfExists(Path.Combine(studyDir, "game_scarlett_master-run.md"));
        else if (cmd == "diagnostics:open-controls-ini") OpenControlsIni();
        else if (cmd == "diagnostics:boost-nv-heap") BoostNvidiaShaderHeap(core);
        else if (cmd == "diagnostics:force-rewarm") await ForceRewarmAsync(core);
    }

    private void SetFullscreen(bool enable)
    {
        if (fullscreen == enable) return;
        fullscreen = enable;
        if (enable)
        {
            previousWindowState = WindowState;
            previousWindowBounds = RestoreBounds;
            WindowStyle = WindowStyle.None;
            ResizeMode = ResizeMode.NoResize;
            WindowState = WindowState.Maximized;
        }
        else
        {
            WindowStyle = WindowStyle.SingleBorderWindow;
            ResizeMode = ResizeMode.CanResize;
            WindowState = previousWindowState == WindowState.Maximized ? WindowState.Maximized : WindowState.Normal;
            if (previousWindowBounds.Width > 0 && previousWindowBounds.Height > 0 && WindowState == WindowState.Normal)
            {
                Left = previousWindowBounds.Left;
                Top = previousWindowBounds.Top;
                Width = previousWindowBounds.Width;
                Height = previousWindowBounds.Height;
            }
        }
        ResizeGameSurface();
    }

    private void SetMenuMusic(CoreWebView2 core, bool muted)
    {
        if (soundtrack != null)
        {
            soundtrack.SetMuted(muted);
            return;
        }
        soundtrack = new ForgeSoundtrack(launcherDir, muted, available =>
        {
            if (!closed) Dispatcher.InvokeAsync(() =>
                core.PostWebMessageAsString(available ? "menu-music:ready" : "menu-music:unavailable"));
        });
    }

    // === Embedded Game Surface inside the SAME Vice City Forge Window ===
    private IntPtr CreateGameSurface()
    {
        DestroyGameSurface();
        IntPtr parent = new WindowInteropHelper(this).Handle;
        // WS_CHILD (0x40000000) | WS_CLIPCHILDREN (0x02000000) | WS_CLIPSIBLINGS (0x04000000) | SS_BLACKRECT (0x00000004)
        // WS_CLIPCHILDREN is critical so the STATIC host never paints white over the DX12 child HWND!
        gameSurface = CreateWindowEx(0, "STATIC", null, 0x46000004, 0, 0, 1, 1,
            parent, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
        ResizeGameSurface();
        return gameSurface;
    }

    private void RevealNativeGame(Process proc)
    {
        if (closed) return;
        if (soundtrack != null) soundtrack.Silence();
        Topmost = false;
        Hide();
        try
        {
            proc.Refresh();
            IntPtr mw = proc.MainWindowHandle;
            if (mw != IntPtr.Zero)
            {
                ShowWindow(mw, 5);
                SetForegroundWindow(mw);
            }
        }
        catch { }
        StartInGameHotkeys();
    }

    private void StartInGameHotkeys()
    {
        StopInGameHotkeys();
        bool wasExit = false;
        hotkeyTimer = new DispatcherTimer(DispatcherPriority.Background)
        {
            Interval = TimeSpan.FromMilliseconds(50)
        };
        hotkeyTimer.Tick += delegate
        {
            bool alt = GetAsyncKeyState(0x12) < 0;
            bool exitNow = alt && GetAsyncKeyState(0x79) < 0; // Alt+F10 returns to Forge
            if (exitNow && !wasExit) StopActiveProcess();
            wasExit = exitNow;
        };
        hotkeyTimer.Start();
    }

    private void StopInGameHotkeys()
    {
        if (hotkeyTimer != null)
        {
            hotkeyTimer.Stop();
            hotkeyTimer = null;
        }
    }

    private void DestroyGameSurface()
    {
        StopInGameHotkeys();
        if (gameSurface != IntPtr.Zero)
        {
            DestroyWindow(gameSurface);
            gameSurface = IntPtr.Zero;
        }
    }

    private void RestoreLauncherAfterGame()
    {
        StopInGameHotkeys();
        DestroyGameSurface();
        if (closed) return;
        Topmost = false;
        returnToMenu.Visibility = Visibility.Collapsed;
        view.Visibility = Visibility.Visible;
        if (!IsVisible) Show();
        if (fullscreen != fullscreenBeforeGame) SetFullscreen(fullscreenBeforeGame);
        Activate();
        view.Focus();
        if (soundtrack != null) soundtrack.RestoreMenu();
    }

    private void ResizeGameSurface()
    {
        if (gameSurface == IntPtr.Zero) return;
        NativeRect rect;
        if (!GetClientRect(new WindowInteropHelper(this).Handle, out rect)) return;
        double scale = 1.0;
        var src = PresentationSource.FromVisual(this);
        if (src != null && src.CompositionTarget != null) scale = src.CompositionTarget.TransformToDevice.M22;
        int bar = returnToMenu.Visibility == Visibility.Visible ? (int)Math.Ceiling(36 * scale) : 0;
        int w = Math.Max(1, rect.Right - rect.Left);
        int h = Math.Max(1, rect.Bottom - rect.Top - bar);
        SetWindowPos(gameSurface, IntPtr.Zero, 0, bar, w, h, 0x0014);
        EnumChildWindows(gameSurface, delegate(IntPtr child, IntPtr unused)
        {
            SetWindowPos(child, IntPtr.Zero, 0, 0, w, h, 0x4014);
            return false;
        }, IntPtr.Zero);
    }

    private void EmbedExternalWindow(IntPtr hwnd)
    {
        if (hwnd == IntPtr.Zero || gameSurface == IntPtr.Zero) return;
        const int GWL_STYLE = -16;
        long style = GetWindowLongPtr(hwnd, GWL_STYLE).ToInt64();
        const long frame = 0x00CF0000L | 0x80000000L; // WS_OVERLAPPEDWINDOW | WS_POPUP
        const long childStyle = 0x40000000L | 0x10000000L | 0x04000000L; // WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS
        SetWindowLongPtr(hwnd, GWL_STYLE, new IntPtr((style & ~frame) | childStyle));
        SetParent(hwnd, gameSurface);
        ResizeGameSurface();
    }

    // === Settings INI & Options INI Persistence (Strict UTF-8 NO BOM) ===
    private static Dictionary<string, string> ParseIni(string path)
    {
        var map = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        if (!File.Exists(path)) return map;
        foreach (string raw in File.ReadAllLines(path, Encoding.UTF8))
        {
            string line = raw.TrimStart('\uFEFF');
            int semi = line.IndexOf(';');
            int hash = line.IndexOf('#');
            int cut = (semi >= 0 && hash >= 0) ? Math.Min(semi, hash) : Math.Max(semi, hash);
            if (cut >= 0) line = line.Substring(0, cut);
            line = line.Trim();
            if (line.Length == 0) continue;
            int eq = line.IndexOf('=');
            if (eq <= 0) continue;
            string k = line.Substring(0, eq).Trim();
            string v = line.Substring(eq + 1).Trim();
            if (k.Length > 0 && !string.Equals(v, "default", StringComparison.OrdinalIgnoreCase))
                map[k] = v;
        }
        return map;
    }

    private static string GetOpt(Dictionary<string, string> map, string key, string def)
    {
        string v;
        return map != null && map.TryGetValue(key, out v) && !string.IsNullOrWhiteSpace(v) ? v.Trim() : def;
    }

    private Dictionary<string, string> LoadEngineState()
    {
        var state = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
        {
            { "engineBackend", "genesis" },
            { "console", "auto" },
            { "gameLanguage", File.Exists(Path.Combine(releaseDir, "winmm.dll")) && File.Exists(Path.Combine(releaseDir, "gtavi_ar_dict.bin")) ? "ar" : "en" },
            { "arabicFont", "default" },
            { "arabicScale", "1.00" },
            { "arabicMenu", File.Exists(Path.Combine(releaseDir, "dxgi.dll")) ? "with-menu" : "text-only" },
            { "fullscreen", "on" },
            { "frame_rate", "60" },
            { "cores", "fast" },
            { "recording_threads", "8" },
            { "stream_budget", "default" },
            { "cardBudget", "default" },
            { "buttonPrompts", "auto" },
            { "dsTriggers", "on" },
            { "trainer", "on" },
            { "hdrOutput", "off" },
            { "exitButton", "off" },
            { "shaderWarmup", "auto" },
            { "benchmarkOverlay", "off" },
            { "skipIntro", "on" },
            { "dred", "off" },
            { "afterGameExit", "close" },
            { "forgeFullscreen", "off" }
        };

        if (File.Exists(launcherStatePath))
        {
            try
            {
                var saved = json.Deserialize<Dictionary<string, object>>(File.ReadAllText(launcherStatePath, Encoding.UTF8));
                if (saved != null)
                {
                    foreach (var kv in saved)
                        if (kv.Value != null) state[kv.Key] = kv.Value.ToString();
                }
            }
            catch { }
        }

        var opt = ParseIni(optionsIniPath);
        foreach (string key in new[] { "console", "fullscreen", "frame_rate", "cores", "recording_threads", "stream_budget" })
        {
            if (opt.ContainsKey(key)) state[key] = opt[key];
        }
        return state;
    }

    private void SendSettingsState(CoreWebView2 core, string notice)
    {
        var engine = LoadEngineState();
        var larp = ParseIni(settingsIniPath);
        var payload = new Dictionary<string, object>
        {
            { "engine", engine },
            { "larp", larp }
        };
        if (!string.IsNullOrEmpty(notice)) payload["notice"] = notice;
        core.PostWebMessageAsString("settings:state:" + json.Serialize(payload));
        if (GetOpt(engine, "forgeFullscreen", "off") == "on") SetFullscreen(true);
    }

    private void RestoreSavedSettings(CoreWebView2 core)
    {
        try
        {
            if (File.Exists(settingsBackupPath))
            {
                string content = File.ReadAllText(settingsBackupPath, Encoding.UTF8).TrimStart('\uFEFF');
                Directory.CreateDirectory(Path.GetDirectoryName(settingsIniPath));
                File.WriteAllText(settingsIniPath, content, new UTF8Encoding(false));
            }
            SendSettingsState(core, "Restored your saved settings.");
        }
        catch (Exception ex)
        {
            SendSettingsState(core, "Restore failed: " + ex.Message);
        }
    }

    private void SaveSettingsPayload(string jsonText)
    {
        try
        {
            var data = json.Deserialize<Dictionary<string, object>>(jsonText);
            if (data == null) return;

            if (data.ContainsKey("engine") && data["engine"] is Dictionary<string, object>)
            {
                var eng = (Dictionary<string, object>)data["engine"];
                var cleanEng = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                foreach (var kv in eng)
                    if (kv.Value != null) cleanEng[kv.Key] = kv.Value.ToString();
                File.WriteAllText(launcherStatePath, json.Serialize(cleanEng), new UTF8Encoding(false));
                WriteOptionsIni(cleanEng);
            }

            if (data.ContainsKey("larp") && data["larp"] is Dictionary<string, object>)
            {
                WriteSettingsIni((Dictionary<string, object>)data["larp"]);
            }
        }
        catch (Exception ex)
        {
            Trace.TraceWarning("SaveSettingsPayload: " + ex.Message);
        }
    }

    private void WriteOptionsIni(Dictionary<string, string> eng)
    {
        var sb = new StringBuilder();
        sb.AppendLine("; Genesis Engine launch options: synced by Vice City Forge Launcher & Play-Genesis.ps1.");
        sb.AppendLine();
        sb.AppendLine("console = " + GetOpt(eng, "console", "auto"));
        sb.AppendLine("resolution = default");
        sb.AppendLine("fullscreen = " + GetOpt(eng, "fullscreen", "on"));
        sb.AppendLine("frame_rate = " + GetOpt(eng, "frame_rate", "60"));
        sb.AppendLine("cores = " + GetOpt(eng, "cores", "fast"));
        sb.AppendLine("recording_threads = " + GetOpt(eng, "recording_threads", "8"));
        sb.AppendLine("stream_budget = " + GetOpt(eng, "stream_budget", "default"));
        File.WriteAllText(optionsIniPath, sb.ToString(), new UTF8Encoding(false));
    }

    private void WriteSettingsIni(Dictionary<string, object> larpObj)
    {
        Directory.CreateDirectory(Path.GetDirectoryName(settingsIniPath));
        var sb = new StringBuilder();
        sb.AppendLine("# Genesis Engine / LARP graphics settings (managed by Vice City Forge & F10 menu)");
        foreach (var kv in larpObj.OrderBy(k => k.Key, StringComparer.Ordinal))
        {
            string val = kv.Value == null ? "" : kv.Value.ToString().Trim();
            if (val.Length == 0 || string.Equals(val, "default", StringComparison.OrdinalIgnoreCase)) continue;
            sb.Append(kv.Key).Append(" = ").AppendLine(val);
        }
        string tmp = settingsIniPath + ".tmp";
        File.WriteAllText(tmp, sb.ToString(), new UTF8Encoding(false));
        if (File.Exists(settingsIniPath)) File.Replace(tmp, settingsIniPath, null);
        else File.Move(tmp, settingsIniPath);
    }

    // === Folder Selection & Verification ===
    private static string RememberedFolderFile()
    {
        return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
            "GEN-LARP", "game-folder.txt");
    }

    private void RestoreOrAutoSelectGameFolder(CoreWebView2 core)
    {
        string remembered = RememberedFolderFile();
        string[] candidates =
        {
            File.Exists(remembered) ? File.ReadAllText(remembered).Trim() : null,
            FindUp(root, "GTA6.Xbox.v1.0.2.1-CYBERLEEK"),
            @"E:\GTA 6\GTA6.Xbox.v1.0.2.1-CYBERLEEK"
        };
        foreach (string folder in candidates)
        {
            if (string.IsNullOrEmpty(folder)) continue;
            if (File.Exists(Path.Combine(folder, "game_scarlett_master.exe")))
            {
                SelectFolder(core, folder, false);
                return;
            }
        }
    }

    private void ChooseGame(CoreWebView2 core)
    {
        using (var dialog = new System.Windows.Forms.FolderBrowserDialog
        {
            Description = arabicUi ? "اختر مجلد لعبة GTA VI" : "Choose the GTA VI game folder",
            ShowNewFolderButton = false,
            SelectedPath = selectedPath == null ? "" : Path.GetDirectoryName(selectedPath)
        })
        {
            if (dialog.ShowDialog(new FolderDialogOwner(new WindowInteropHelper(this).Handle)) != System.Windows.Forms.DialogResult.OK)
            {
                core.PostWebMessageAsString("game:cancelled");
                return;
            }
            SelectFolder(core, dialog.SelectedPath, true);
        }
    }

    private void SelectFolder(CoreWebView2 core, string folder, bool remember)
    {
        string exe = Path.Combine(folder, "game_scarlett_master.exe");
        if (!File.Exists(exe))
        {
            core.PostWebMessageAsString("game:folder-error:Choose the folder that contains game_scarlett_master.exe.");
            return;
        }
        if (remember)
        {
            try
            {
                string file = RememberedFolderFile();
                Directory.CreateDirectory(Path.GetDirectoryName(file));
                File.WriteAllText(file, folder, new UTF8Encoding(false));
            }
            catch { }
        }
        selectedPath = exe;
        selectionToken = Guid.NewGuid().ToString("N");
        core.PostWebMessageAsString("game:chosen:" + selectionToken + ":" + new DirectoryInfo(folder).Name);
    }

    private void ServeSelection(CoreWebView2 core, CoreWebView2WebResourceRequestedEventArgs request)
    {
        if (selectionToken != null && request.Request.Method == "GET" &&
            request.Request.Uri == SelectedFilePrefix + selectionToken)
        {
            try
            {
                var stream = File.OpenRead(selectedPath);
                if (stream.Length <= 512L * 1024 * 1024)
                {
                    request.Response = core.Environment.CreateWebResourceResponse(stream, 200, "OK",
                        "Content-Type: application/octet-stream\r\n" + SelectionHeaders);
                    return;
                }
                stream.Dispose();
            }
            catch { }
        }
        request.Response = core.Environment.CreateWebResourceResponse(null, 404, "Not Found", SelectionHeaders);
    }

    private async Task CheckGameSelection(CoreWebView2 core, int reqId, string path)
    {
        launchRequest = reqId;
        inspectedPath = path;
        launchPath = null;

        string report = await Task.Run(() => VerifyFiles(path));
        if (closed || launchRequest != reqId) return;

        bool ready = path != null && File.Exists(genesisExe) && report.StartsWith("Genesis Engine: ready", StringComparison.Ordinal);
        if (ready) launchPath = path;
        core.PostWebMessageAsString("backend:result:" + reqId + ":" + (ready ? "ready:" : "blocked:") + report);
    }

    private string VerifyFiles(string path)
    {
        if (string.IsNullOrEmpty(path) || !File.Exists(path))
            return "Choose the GTA VI Xbox executable.";
        if (!File.Exists(genesisExe))
            return "GEN-LARP engine missing at " + genesisExe;

        string manifest = Path.Combine(launcherDir, "game-files.tsv");
        string folder = Path.GetDirectoryName(path);
        int matching = 0, mismatched = 0, missing = 0;
        if (File.Exists(manifest))
        {
            foreach (string line in File.ReadAllLines(manifest))
            {
                string[] parts = line.Split('\t');
                if (parts.Length != 2) continue;
                long expected;
                if (!long.TryParse(parts[0], out expected)) continue;
                string f = Path.Combine(folder, parts[1].Replace('/', Path.DirectorySeparatorChar));
                if (!File.Exists(f)) missing++;
                else if (new FileInfo(f).Length != expected) mismatched++;
                else matching++;
            }
        }
        if (missing > 0 || mismatched > 0)
            return string.Format(CultureInfo.InvariantCulture,
                "Files: {0} matching, {1} size mismatches, {2} missing", matching, mismatched, missing);

        string cores = File.Exists(larp124Exe) ? "Genesis Engine + LarpCity v1.2.4" : "Genesis Engine";
        return string.Format(CultureInfo.InvariantCulture,
            "Genesis Engine: ready ({0})\nFiles: {1} matching, 0 size mismatches, 0 missing",
            cores, matching);
    }

    // === Runtime DLL Sync + FIXED Silent Arabic Localization (winmm.dll = Arabic, dxgi.dll = Menyoo) ===
    private void SyncRuntimeDlls()
    {
        string d3dSrc = Path.Combine(runtimeDir, "D3D12");
        string d3dDst = Path.Combine(releaseDir, "D3D12");
        if (Directory.Exists(d3dSrc) && !File.Exists(Path.Combine(d3dDst, "D3D12Core.dll")))
        {
            Directory.CreateDirectory(d3dDst);
            foreach (string file in Directory.GetFiles(d3dSrc))
                File.Copy(file, Path.Combine(d3dDst, Path.GetFileName(file)), true);
        }
        foreach (string dll in new[] { "SDL3.dll", "msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll" })
        {
            string src = Path.Combine(runtimeDir, dll);
            string dst = Path.Combine(releaseDir, dll);
            if (File.Exists(src) && !File.Exists(dst)) File.Copy(src, dst, true);
        }
    }

    private static void RemoveArabicFilesFromDir(string binDir)
    {
        foreach (string f in new[] { "winmm.dll", "dxgi.dll", "gtavi_ar_dict.bin", "gtavi_ar_font.cfx", ".meerab-gtavi.json", ".meerab-menyoo.json", ".genesis-ar-stamp.txt" })
        {
            string p = Path.Combine(binDir, f);
            if (File.Exists(p)) { try { File.Delete(p); } catch { } }
        }
        string menyooDir = Path.Combine(binDir, "menyooStuff");
        if (Directory.Exists(menyooDir)) { try { Directory.Delete(menyooDir, true); } catch { } }
    }

    private static void CopyDirectory(string src, string dst)
    {
        Directory.CreateDirectory(dst);
        foreach (string file in Directory.GetFiles(src))
            File.Copy(file, Path.Combine(dst, Path.GetFileName(file)), true);
        foreach (string dir in Directory.GetDirectories(src))
            CopyDirectory(dir, Path.Combine(dst, Path.GetFileName(dir)));
    }

    private async Task ApplyGameLanguageAsync(CoreWebView2 core, Dictionary<string, string> eng, string targetBinDir, CancellationToken ct)
    {
        string lang = GetOpt(eng, "gameLanguage", "en");
        if (lang != "ar")
        {
            if (File.Exists(Path.Combine(targetBinDir, "winmm.dll")) || File.Exists(Path.Combine(targetBinDir, "gtavi_ar_dict.bin")) || File.Exists(Path.Combine(targetBinDir, "dxgi.dll")))
            {
                PostProgress(core, "Restoring original English...", 6, "Removing Arabic localization hook", "LANGUAGE", true);
                await Task.Run(() => RemoveArabicFilesFromDir(targetBinDir), ct);
            }
            return;
        }

        string fontId = GetOpt(eng, "arabicFont", "default");
        string scale = GetOpt(eng, "arabicScale", "1.00");

        // Always install ONLY clean Arabic localization (winmm.dll + dict + font) — NEVER the F7 mod menu (dxgi.dll/menyooStuff)!
        string stampFile = Path.Combine(targetBinDir, ".genesis-ar-stamp.txt");
        string desiredStamp = "v3-clean|" + fontId + "|" + scale;
        bool alreadyReady = File.Exists(stampFile)
            && File.Exists(Path.Combine(targetBinDir, "winmm.dll"))
            && File.Exists(Path.Combine(targetBinDir, "gtavi_ar_dict.bin"))
            && File.Exists(Path.Combine(targetBinDir, "gtavi_ar_font.cfx"))
            && !File.Exists(Path.Combine(targetBinDir, "dxgi.dll"))
            && !Directory.Exists(Path.Combine(targetBinDir, "menyooStuff"))
            && File.ReadAllText(stampFile).Trim() == desiredStamp;
        if (alreadyReady) return;

        if (!File.Exists(arabicInstallerExe))
            throw new FileNotFoundException("Arabic localization package not found at: " + arabicInstallerExe);

        PostProgress(core, "Applying Arabic localization...", 8,
            string.Format(CultureInfo.InvariantCulture, "Font: {0}  •  Scale: {1}x", fontId, scale), "ARABIC MOD", true);

        await Task.Run(() =>
        {
            string stageRoot = Path.Combine(cacheDir, "arabic-stage");
            string stageBin = Path.Combine(stageRoot, "bin");
            Directory.CreateDirectory(stageBin);
            string markerExe = Path.Combine(stageBin, "larp.exe");
            if (!File.Exists(markerExe)) File.Copy(genesisExe, markerExe, true);

            string cliArgs = string.Format(CultureInfo.InvariantCulture,
                "/quiet /install \"{0}\" /font {1} /scale {2} /menulang ar /openkey F7",
                stageRoot, fontId, scale);
            var psi = new ProcessStartInfo(arabicInstallerExe, cliArgs)
            {
                UseShellExecute = false,
                CreateNoWindow = true,
                WindowStyle = ProcessWindowStyle.Hidden
            };
            using (var p = Process.Start(psi))
            {
                if (p != null && !p.WaitForExit(45000)) { try { p.Kill(); } catch { } }
            }

            // Copy ONLY the Arabic localization runtime (winmm.dll + dict + compiled font!) into targetBinDir
            foreach (string f in new[] { "winmm.dll", "gtavi_ar_dict.bin", "gtavi_ar_font.cfx", ".meerab-gtavi.json" })
            {
                string s = Path.Combine(stageBin, f);
                if (File.Exists(s)) File.Copy(s, Path.Combine(targetBinDir, f), true);
            }

            // Always remove the optional mod menu (dxgi.dll + menyooStuff) so only Arabic text runs
            foreach (string f in new[] { "dxgi.dll", ".meerab-menyoo.json" })
            {
                string p = Path.Combine(targetBinDir, f);
                if (File.Exists(p)) { try { File.Delete(p); } catch { } }
            }
            string mDst = Path.Combine(targetBinDir, "menyooStuff");
            if (Directory.Exists(mDst)) { try { Directory.Delete(mDst, true); } catch { } }

            File.WriteAllText(stampFile, desiredStamp, new UTF8Encoding(false));
        }, ct);
    }

    // === Engine Environment Builder (Genesis + LarpCity v1.2.4 options) ===
    private void ConfigureEngineEnv(ProcessStartInfo psi, Dictionary<string, string> eng, bool useLarp124)
    {
        Directory.CreateDirectory(cacheDir);
        Directory.CreateDirectory(dataDir);
        Directory.CreateDirectory(logsDir);
        Directory.CreateDirectory(studyDir);

        psi.EnvironmentVariables["LARP_CACHE_DIR"] = useLarp124 ? Path.Combine(cacheDir, "larp-v124") : cacheDir;
        if (useLarp124) Directory.CreateDirectory(Path.Combine(cacheDir, "larp-v124"));
        psi.EnvironmentVariables["LARP_DATA_DIR"] = dataDir;
        psi.EnvironmentVariables.Remove("LARP_FRAME_RATE"); // Keep settings.ini synced 1:1 with F10 menu!
        psi.EnvironmentVariables["LARP_FULLSCREEN"] = GetOpt(eng, "fullscreen", "on") == "off" ? "0" : "1";
        psi.EnvironmentVariables.Remove("LARP_RESOLUTION"); // Never override user's settings.ini resolution!

        string cores = GetOpt(eng, "cores", "fast");
        if (cores != "default") psi.EnvironmentVariables["LARP_CORES"] = cores;
        string workers = GetOpt(eng, "recording_threads", "8");
        if (workers != "default") psi.EnvironmentVariables["LARP_SUBRENDER_WORKERS"] = workers;

        if (GetOpt(eng, "benchmarkOverlay", "off") == "on") psi.EnvironmentVariables["LARP_PERF_OVERLAY"] = "1";
        else psi.EnvironmentVariables.Remove("LARP_PERF_OVERLAY");

        if (GetOpt(eng, "dred", "off") == "on") psi.EnvironmentVariables["GENESIS_DRED"] = "1";
        else psi.EnvironmentVariables.Remove("GENESIS_DRED");

        // LarpCity v1.2.4 features
        psi.EnvironmentVariables["LARP_PROMPTS"] = GetOpt(eng, "buttonPrompts", "auto");
        psi.EnvironmentVariables["LARP_DS_TRIGGERS"] = GetOpt(eng, "dsTriggers", "on") == "on" ? "1" : "0";
        psi.EnvironmentVariables["LARP_TRAINER"] = GetOpt(eng, "trainer", "on") == "on" ? "1" : "0";
        if (GetOpt(eng, "hdrOutput", "off") == "on") psi.EnvironmentVariables["LARP_HDR"] = "1";
        else psi.EnvironmentVariables.Remove("LARP_HDR");

        string dlss5Dir = Path.Combine(runtimeDir, "dlss5");
        bool wantDlss5 = File.Exists(settingsIniPath) &&
            File.ReadAllText(settingsIniPath).IndexOf("upscaler = dlss5", StringComparison.OrdinalIgnoreCase) >= 0;
        string dlss = (wantDlss5 && File.Exists(Path.Combine(dlss5Dir, "nvngx_dlss.dll")))
            ? dlss5Dir
            : Path.Combine(runtimeDir, "dlss");
        if (Directory.Exists(dlss)) psi.EnvironmentVariables["LARP_DLSS_PATH"] = dlss;
        string fsr = useLarp124 ? Path.Combine(larp124Dir, "fsr") : Path.Combine(runtimeDir, "fsr");
        if (Directory.Exists(fsr)) psi.EnvironmentVariables["LARP_FSR_PATH"] = fsr;
        string mfg = Path.Combine(runtimeDir, "mfg", "MFGUnlocker.dll");
        if (File.Exists(mfg)) psi.EnvironmentVariables["LARP_MFG_UNLOCKER"] = mfg;

        if (useLarp124)
        {
            psi.EnvironmentVariables["LARP_SHADER_REPLACE"] = Path.Combine(larp124Dir, "shader-replace");
        }
        else
        {
            string shaderRep = Path.Combine(root, "target", "shader-replace");
            if (!Directory.Exists(shaderRep)) shaderRep = Path.Combine(runtimeDir, "shader-replace");
            if (Directory.Exists(shaderRep)) psi.EnvironmentVariables["LARP_SHADER_REPLACE"] = shaderRep;
        }

        psi.EnvironmentVariables["GENESIS_REPORT"] = Path.Combine(studyDir, "game_scarlett_master-run.md");
    }

    private void PostProgress(CoreWebView2 core, string stage, int percent, string detail, string phase, bool cancellable)
    {
        if (closed) return;
        string msg = "play:progress:" + json.Serialize(new Dictionary<string, object>
        {
            { "stage", stage },
            { "percent", percent },
            { "detail", detail ?? "" },
            { "phase", phase ?? "GENESIS ENGINE" },
            { "cancellable", cancellable }
        });
        Dispatcher.InvokeAsync(() => { if (!closed) core.PostWebMessageAsString(msg); });
    }

    // === In-Launcher Warm-Up & Seamless Embedded Gameplay ===
    private async Task<bool> RunWarmAsync(CoreWebView2 core, Dictionary<string, string> eng, bool force, CancellationToken ct)
    {
        var psi = new ProcessStartInfo(genesisExe, force ? "warm --force" : "warm")
        {
            WorkingDirectory = root,
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true
        };
        ConfigureEngineEnv(psi, eng, false);

        var pctRegex = new Regex(@"\((\d+)%\)", RegexOptions.Compiled);
        var shaderRegex = new Regex(@"warm:\s*shaders\s+(\d+)/(\d+)\s*\((\d+)%\)", RegexOptions.Compiled);
        var psoRegex = new Regex(@"warm:\s*(\d+)/(\d+)\s*\((\d+)%\)", RegexOptions.Compiled);

        bool switchedMusic = false;
        using (var proc = Process.Start(psi))
        {
            if (proc == null) return false;
            activeProcess = proc;

            Action<string> onLine = line =>
            {
                if (string.IsNullOrWhiteSpace(line)) return;
                if (line.IndexOf("saved stamp matched", StringComparison.OrdinalIgnoreCase) >= 0)
                {
                    PostProgress(core, "Cache ready — launching GTA VI...", 92, line.Trim(), "CACHE READY", true);
                    return;
                }
                var sm = shaderRegex.Match(line);
                if (sm.Success)
                {
                    if (!switchedMusic) { switchedMusic = true; Dispatcher.InvokeAsync(() => { if (soundtrack != null) soundtrack.StartShaders(); }); }
                    int p = int.Parse(sm.Groups[3].Value, CultureInfo.InvariantCulture);
                    PostProgress(core, "Translating shaders...", 12 + (int)(p * 0.36),
                        string.Format(CultureInfo.InvariantCulture, "Shaders {0} / {1} ({2}%)", sm.Groups[1].Value, sm.Groups[2].Value, p),
                        "SHADERS", true);
                    return;
                }
                var pm = psoRegex.Match(line);
                if (pm.Success)
                {
                    if (!switchedMusic) { switchedMusic = true; Dispatcher.InvokeAsync(() => { if (soundtrack != null) soundtrack.StartShaders(); }); }
                    int p = int.Parse(pm.Groups[3].Value, CultureInfo.InvariantCulture);
                    PostProgress(core, "Warming pipelines...", 48 + (int)(p * 0.44),
                        string.Format(CultureInfo.InvariantCulture, "Pipelines {0} / {1} ({2}%)", pm.Groups[1].Value, pm.Groups[2].Value, p),
                        "PIPELINES", true);
                    return;
                }
                var m = pctRegex.Match(line);
                if (m.Success)
                {
                    int p = int.Parse(m.Groups[1].Value, CultureInfo.InvariantCulture);
                    PostProgress(core, "Warming pipelines...", 12 + (int)(p * 0.80), line.Trim(), "GENESIS WARM-UP", true);
                }
            };

            Task tOut = ReadLinesAsync(proc.StandardOutput, onLine, ct);
            Task tErr = ReadLinesAsync(proc.StandardError, onLine, ct);
            await Task.Run(() =>
            {
                while (!proc.WaitForExit(100))
                {
                    if (ct.IsCancellationRequested) { try { proc.Kill(); } catch { } break; }
                }
            });
            try { await Task.WhenAll(tOut, tErr); } catch { }
            activeProcess = null;
            return !ct.IsCancellationRequested;
        }
    }

    private async Task ForceRewarmAsync(CoreWebView2 core)
    {
        if (playing) return;
        playing = true;
        playCts = new CancellationTokenSource();
        try
        {
            SyncRuntimeDlls();
            var eng = LoadEngineState();
            bool ok = await RunWarmAsync(core, eng, true, playCts.Token);
            if (soundtrack != null) soundtrack.RestoreMenu();
            core.PostWebMessageAsString("play:result:" + (ok ? "Shader & pipeline cache warmed successfully." : "Launch stopped."));
        }
        catch (Exception ex)
        {
            if (soundtrack != null) soundtrack.RestoreMenu();
            core.PostWebMessageAsString("play:result:Launch failed: " + ex.Message);
        }
        finally
        {
            playing = false;
            if (playCts != null) playCts.Dispose();
            playCts = null;
        }
    }

    private string ResolveConsoleForLarp124(Dictionary<string, string> eng)
    {
        string c = GetOpt(eng, "console", "auto");
        if (c == "series-s" || c == "series-x") return c;
        var larp = ParseIni(settingsIniPath);
        string res = GetOpt(larp, "resolution", "");
        if (res == "1920x1080" || res == "1664x936" || res == "1280x720") return "series-s";
        return "series-x";
    }

    private async Task RunGameAsync(CoreWebView2 core, string jsonPayload)
    {
        if (playing || string.IsNullOrEmpty(launchPath)) return;
        playing = true;
        closeAfterPlayback = false;
        fullscreenBeforeGame = fullscreen;
        playCts = new CancellationTokenSource();
        var ct = playCts.Token;

        try
        {
            var eng = LoadEngineState();
            try
            {
                var parsed = json.Deserialize<Dictionary<string, object>>(jsonPayload);
                if (parsed != null)
                {
                    if (parsed.ContainsKey("engine") && parsed["engine"] is Dictionary<string, object>)
                    {
                        foreach (var kv in (Dictionary<string, object>)parsed["engine"])
                            if (kv.Value != null) eng[kv.Key] = kv.Value.ToString();
                        File.WriteAllText(launcherStatePath, json.Serialize(eng), new UTF8Encoding(false));
                        WriteOptionsIni(eng);
                    }
                    if (parsed.ContainsKey("larp") && parsed["larp"] is Dictionary<string, object>)
                    {
                        var larpDict = (Dictionary<string, object>)parsed["larp"];
                        // Sync engine frame_rate into settings.ini if larp doesn't specify one
                        if ((!larpDict.ContainsKey("frame_rate") || larpDict["frame_rate"] == null || string.Equals(larpDict["frame_rate"].ToString(), "default", StringComparison.OrdinalIgnoreCase))
                            && eng.ContainsKey("frame_rate") && !string.IsNullOrWhiteSpace(eng["frame_rate"]) && eng["frame_rate"] != "default")
                        {
                            larpDict["frame_rate"] = eng["frame_rate"];
                        }
                        WriteSettingsIni(larpDict);
                    }
                }
            }
            catch { }

            bool useLarp124 = false;
            string targetExe = genesisExe;
            string targetBinDir = releaseDir;

            if (!useLarp124) SyncRuntimeDlls();
            await ApplyGameLanguageAsync(core, eng, targetBinDir, ct);
            if (ct.IsCancellationRequested) throw new OperationCanceledException();

            string warmMode = GetOpt(eng, "shaderWarmup", "auto");
            if (!useLarp124 && warmMode != "skip")
            {
                PostProgress(core, "Checking shader & pipeline cache...", 12, "Verifying saved cache stamp...", "CACHE CHECK", true);
                bool ok = await RunWarmAsync(core, eng, warmMode == "force", ct);
                if (!ok || ct.IsCancellationRequested) throw new OperationCanceledException();
            }

            PostProgress(core, "Starting GTA VI...", 96,
                useLarp124 ? "Starting LarpCity v1.2.6-rc.1..." : "Starting GEN-LARP...",
                "LOADING GAME", true);

            // Keep the launcher loading screen smoothly on top until the exact first
            // frame of GTA VI is presented (native top-level DXGI swap chain for 100%
            // DLSS Frame Generation + Tearing compatibility with zero white screen!).
            if (GetOpt(eng, "fullscreen", "on") == "on" && !fullscreen)
            {
                SetFullscreen(true);
            }
            Topmost = true;

            string presentEventName = "Local\\ForgePresent-" + Guid.NewGuid().ToString("N");

            string consoleArg = useLarp124 ? ResolveConsoleForLarp124(eng) : GetOpt(eng, "console", "auto");
            if (!useLarp124 && consoleArg != "series-s" && consoleArg != "series-x") consoleArg = "series-s"; // GEN-LARP: the engine takes series-x or series-s; "auto" is Series S, as Genesis chose on this PC
            string budget = GetOpt(eng, "stream_budget", "default");
            string cardBudget = GetOpt(eng, "cardBudget", "default");
            bool skipIntro = GetOpt(eng, "skipIntro", "on") != "off";

            var argsSb = new StringBuilder();
            argsSb.Append("run \"").Append(launchPath).Append("\" --execute --console ").Append(consoleArg);
            if (budget != "default") argsSb.Append(" --stream-budget ").Append(budget);
            if (useLarp124 && cardBudget != "default") argsSb.Append(" --card-budget ").Append(cardBudget);
            argsSb.Append(" --");
            if (skipIntro) argsSb.Append(" -skipToIIS");

            var psi = new ProcessStartInfo(targetExe, argsSb.ToString())
            {
                WorkingDirectory = root,
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true
            };
            ConfigureEngineEnv(psi, eng, useLarp124);
            // Do NOT set FORGE_RENDER_PARENT: cross-process WS_CHILD breaks DXGI Flip-Discard + DLSS-FG!
            psi.EnvironmentVariables.Remove("FORGE_RENDER_PARENT");
            psi.EnvironmentVariables["FORGE_PRESENT_EVENT"] = presentEventName;

            string logPath = Path.Combine(logsDir, "play.log");
            string prevLogPath = Path.Combine(logsDir, "play.prev.log");
            try
            {
                if (File.Exists(logPath) && new FileInfo(logPath).Length > 0)
                    File.Copy(logPath, prevLogPath, true);
            }
            catch { }
            int exitCode = 0;

            bool revealed = false;
            using (var presentReady = new EventWaitHandle(false, EventResetMode.ManualReset, presentEventName))
            using (var logWriter = new StreamWriter(logPath, false, new UTF8Encoding(false)) { AutoFlush = true })
            using (var proc = Process.Start(psi))
            {
                if (proc == null) throw new InvalidOperationException("Could not start engine binary: " + targetExe);
                activeProcess = proc;

                object logLock = new object();
                Action<string> writeLog = line =>
                {
                    if (line == null) return;
                    lock (logLock) { try { logWriter.WriteLine(line); } catch { } }
                };

                Task tOut = ReadLinesAsync(proc.StandardOutput, writeLog, ct);
                Task tErr = ReadLinesAsync(proc.StandardError, writeLog, ct);

                var sw = Stopwatch.StartNew();
                await Task.Run(() =>
                {
                    while (!proc.WaitForExit(100))
                    {
                        if (ct.IsCancellationRequested) { try { proc.Kill(); } catch { } break; }
                        if (!revealed)
                        {
                            if (!useLarp124 && presentReady.WaitOne(0))
                            {
                                revealed = true;
                                Dispatcher.InvokeAsync(() => RevealNativeGame(proc));
                            }
                            else if (useLarp124 || sw.ElapsedMilliseconds >= 12000)
                            {
                                proc.Refresh();
                                if (proc.MainWindowHandle != IntPtr.Zero)
                                {
                                    revealed = true;
                                    Dispatcher.InvokeAsync(() => RevealNativeGame(proc));
                                }
                            }
                        }
                    }
                });

                try { await Task.WhenAll(tOut, tErr); } catch { }
                exitCode = proc.ExitCode;
                activeProcess = null;
            }

            bool returnViaHotkey = ct.IsCancellationRequested;
            bool closeOnExit = GetOpt(eng, "afterGameExit", "close") == "close";
            if (!closed && !returnViaHotkey && closeOnExit && (revealed || exitCode == 0 || exitCode == 1))
            {
                StopInGameHotkeys();
                DestroyGameSurface();
                closeAfterPlayback = true;
                return;
            }
            RestoreLauncherAfterGame();
            if (!closed)
            {
                SendSettingsState(core, null);
                string msg = ct.IsCancellationRequested ? "Launch stopped."
                    : exitCode == 0 ? "Game closed."
                    : "Engine exited with code " + exitCode;
                core.PostWebMessageAsString("play:result:" + msg);
            }
        }
        catch (OperationCanceledException)
        {
            RestoreLauncherAfterGame();
            if (!closed) core.PostWebMessageAsString("play:result:Launch stopped.");
        }
        catch (Exception ex)
        {
            RestoreLauncherAfterGame();
            if (!closed) core.PostWebMessageAsString("play:result:Launch failed: " + ex.Message);
        }
        finally
        {
            playing = false;
            if (playCts != null) playCts.Dispose();
            playCts = null;
            if (closeAfterPlayback && !closed) Close();
        }
    }

    private static async Task ReadLinesAsync(StreamReader reader, Action<string> onLine, CancellationToken ct)
    {
        try
        {
            string line;
            while ((line = await reader.ReadLineAsync()) != null)
            {
                onLine(line);
                if (ct.IsCancellationRequested) break;
            }
        }
        catch { }
    }

    private void StopActiveProcess()
    {
        try { if (playCts != null) playCts.Cancel(); } catch { }
        var p = activeProcess;
        if (p != null)
        {
            try
            {
                p.Refresh();
                if (p.MainWindowHandle != IntPtr.Zero)
                    PostMessage(p.MainWindowHandle, 0x0010, IntPtr.Zero, IntPtr.Zero); // WM_CLOSE
                if (!p.HasExited && !p.WaitForExit(1500)) p.Kill();
            }
            catch { }
        }
    }

    private void OpenControlsIni()
    {
        string ctrl = Path.Combine(root, "controls.ini");
        string example = Path.Combine(root, "controls.example.ini");
        if (!File.Exists(ctrl) && File.Exists(example)) File.Copy(example, ctrl, false);
        OpenFileIfExists(File.Exists(ctrl) ? ctrl : example);
    }

    private void BoostNvidiaShaderHeap(CoreWebView2 core)
    {
        if (!File.Exists(larp124Exe))
        {
            core.PostWebMessageAsString("play:result:Launch failed: LarpCity v1.2.4 nv-profile tool not found.");
            return;
        }
        try
        {
            var psi = new ProcessStartInfo(larp124Exe, "nv-profile --mb 2048")
            {
                UseShellExecute = true,
                Verb = "runas"
            };
            using (var p = Process.Start(psi))
            {
                if (p != null) p.WaitForExit(15000);
            }
            core.PostWebMessageAsString("play:result:NVIDIA shader heap boosted to 2048 MB.");
        }
        catch (Exception ex)
        {
            core.PostWebMessageAsString("play:result:Launch failed: " + ex.Message);
        }
    }

    private static void OpenFileIfExists(string path)
    {
        if (File.Exists(path))
        {
            try { Process.Start(new ProcessStartInfo(path) { UseShellExecute = true }); } catch { }
        }
    }

    private sealed class FolderDialogOwner : System.Windows.Forms.IWin32Window
    {
        public FolderDialogOwner(IntPtr handle) { Handle = handle; }
        public IntPtr Handle { get; private set; }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct NativeRect { public int Left, Top, Right, Bottom; }

    private delegate bool ChildCallback(IntPtr window, IntPtr parameter);
    [DllImport("user32.dll")] private static extern bool EnumChildWindows(IntPtr parent, ChildCallback callback, IntPtr parameter);
    [DllImport("user32.dll")] private static extern bool GetClientRect(IntPtr window, out NativeRect rect);
    [DllImport("user32.dll")] private static extern bool DestroyWindow(IntPtr window);
    [DllImport("user32.dll")] private static extern bool ShowWindow(IntPtr window, int command);
    [DllImport("user32.dll")] private static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] private static extern IntPtr SetParent(IntPtr hWndChild, IntPtr hWndNewParent);
    [DllImport("user32.dll")] private static extern bool BringWindowToTop(IntPtr hWnd);
    [DllImport("user32.dll")] private static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] private static extern IntPtr SetFocus(IntPtr hWnd);
    [DllImport("user32.dll")] private static extern bool IsChild(IntPtr hWndParent, IntPtr hWnd);
    [DllImport("user32.dll")] private static extern short GetAsyncKeyState(int key);
    [DllImport("user32.dll")] private static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] private static extern bool PostMessage(IntPtr window, uint message, IntPtr wparam, IntPtr lparam);
    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")] private static extern IntPtr GetWindowLongPtr(IntPtr hWnd, int nIndex);
    [DllImport("user32.dll", EntryPoint = "SetWindowLongPtrW")] private static extern IntPtr SetWindowLongPtr(IntPtr hWnd, int nIndex, IntPtr dwNewLong);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr CreateWindowEx(int extendedStyle, string className, string name,
        int style, int x, int y, int width, int height, IntPtr parent, IntPtr menu, IntPtr instance, IntPtr parameter);
}
