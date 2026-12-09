using System;
using System.Diagnostics;
using System.IO;
using System.Windows.Media;
using System.Windows.Threading;

internal sealed class ForgeSoundtrack : IDisposable
{
    private const double PlaybackVolume = 0.35;
    private const double FadeMilliseconds = 900;
    private readonly Track menu = new Track();
    private readonly Track shaders = new Track();
    private readonly DispatcherTimer timer = new DispatcherTimer
    {
        Interval = TimeSpan.FromMilliseconds(25)
    };
    private readonly Stopwatch fade = new Stopwatch();
    private Track active;
    private bool preparingShaders;
    private bool silent;
    private bool disposed;

    public ForgeSoundtrack(string folder, bool muted, Action<bool> availabilityChanged)
    {
        SetMuted(muted);
        timer.Tick += (_, __) => UpdateFade();
        Open(menu, Path.Combine(folder, "menu-music.mp3"), availabilityChanged);
        Open(shaders, Path.Combine(folder, "shader-music.mp3"), availabilityChanged);
    }

    public void SetMuted(bool muted)
    {
        menu.Player.IsMuted = muted;
        shaders.Player.IsMuted = muted;
    }

    public void StartShaders()
    {
        preparingShaders = true;
        if (shaders.Ready && active != shaders) shaders.Player.Position = TimeSpan.Zero;
        SelectTrack();
    }

    public void RestoreMenu()
    {
        preparingShaders = false;
        silent = false;
        SelectTrack();
    }

    public void Silence()
    {
        silent = true;
        active = null;
        timer.Stop();
        foreach (var track in new[] { menu, shaders })
        {
            track.Player.Volume = 0;
            if (track.Ready) track.Player.Pause();
        }
    }

    private void Open(Track track, string path, Action<bool> availabilityChanged)
    {
        if (!File.Exists(path)) return;
        var player = track.Player;
        player.MediaOpened += delegate
        {
            if (disposed) return;
            track.Ready = true;
            SelectTrack();
            availabilityChanged(true);
        };
        player.MediaEnded += delegate
        {
            if (disposed || !track.Ready) return;
            player.Position = TimeSpan.Zero;
            if (active == track || player.Volume > 0) player.Play();
        };
        player.MediaFailed += delegate
        {
            if (disposed) return;
            track.Ready = false;
            player.Close();
            SelectTrack();
            availabilityChanged(menu.Ready || shaders.Ready);
        };
        player.Open(new Uri(path));
    }

    private void SelectTrack()
    {
        var next = silent ? null : preparingShaders && shaders.Ready ? shaders : menu.Ready ? menu : null;
        if (active == next) return;
        active = next;
        menu.FadeFrom = menu.Player.Volume;
        shaders.FadeFrom = shaders.Player.Volume;
        if (active != null) active.Player.Play();
        fade.Restart();
        timer.Start();
    }

    private void UpdateFade()
    {
        double progress = Math.Min(1, fade.Elapsed.TotalMilliseconds / FadeMilliseconds);
        ApplyFade(menu, progress);
        ApplyFade(shaders, progress);
        if (progress == 1) timer.Stop();
    }

    private void ApplyFade(Track track, double progress)
    {
        if (!track.Ready) return;
        double target = track == active ? PlaybackVolume : 0;
        track.Player.Volume = track.FadeFrom + (target - track.FadeFrom) * progress;
        if (progress == 1 && track != active) track.Player.Pause();
    }

    public void Dispose()
    {
        disposed = true;
        timer.Stop();
        menu.Player.Close();
        shaders.Player.Close();
    }

    private sealed class Track
    {
        public readonly MediaPlayer Player = new MediaPlayer { Volume = 0 };
        public bool Ready;
        public double FadeFrom;
    }
}
