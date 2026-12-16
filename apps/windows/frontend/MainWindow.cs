using System.Diagnostics;
using System.Text.Json;
using Fleeting.Backend;
using Fleeting.UI;
using Microsoft.UI;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Text;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Foundation;
using Windows.Graphics;
using Windows.System;
using Windows.UI.Text;

namespace Fleeting;

/// <summary>
/// 主窗口：只负责展示后端快照、收集输入并发送命令。
/// 所有调度、流程步骤、提醒、设置持久化都在 Rust 后端。
/// </summary>
public sealed class MainWindow : Window
{
    private const string WindowTitle = "流年";

    private readonly FleetingApp _app;
    private readonly bool _startHidden;
    private readonly Window _window;
    private readonly Palette _palette = new();
    private readonly Grid _root;
    private readonly Border _header;
    private readonly Border _nav;
    private readonly ScrollViewer _scroller;
    private readonly StackPanel _pageHost;
    private readonly Border _dbBar;
    private readonly Grid _modalLayer;
    private readonly Grid _toastLayer;
    private readonly DispatcherTimer _toastTimer;
    private readonly DispatcherTimer _geometryTimer;

    private CardWindow? _card;
    private TrayIcon? _tray;
    private string _activeTab = "today";
    private bool _pendingResetScroll;
    private bool _geometryApplied;
    private bool _suppressGeometrySave;
    private bool _quitting;
    private string? _fatalMessage;
    private long _toastShownId;
    private string? _toastShownDetail;

    // 弹层状态：add | flow | settings
    private string _modal = "";
    private bool _addBusy;
    private string _addMode = "flow";
    private string _addTitle = "";
    private string? _addFlowId;
    private string? _addError;
    private string _remRepeat = "once";
    private string _remDate = "";
    private int _remHour;
    private int _remMinute;
    private TextBlock? _remPreviewText;
    private int _previewVersion;
    private string? _flowId;
    private string _flowName = "";
    private List<StepDraft> _flowSteps = [];
    private string? _flowError;

    private sealed class StepDraft
    {
        public string Name = "";
        public uint Minutes = 1440;
    }

    private static readonly (uint Minutes, string Label)[] Durations =
    [
        (30, "30 分钟"),
        (60, "1 小时"),
        (120, "2 小时"),
        (240, "4 小时"),
        (480, "8 小时"),
        (1440, "1 天"),
        (2880, "2 天"),
        (4320, "3 天"),
        (10080, "7 天"),
    ];

    public MainWindow(FleetingApp app, bool startHidden)
    {
        _app = app;
        _startHidden = startHidden;

        _window = this;

        _toastTimer = new DispatcherTimer();
        _toastTimer.Tick += (_, _) => HideToast();
        _geometryTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(650) };
        _geometryTimer.Tick += (_, _) =>
        {
            _geometryTimer.Stop();
            SaveGeometry();
        };

        var p = _palette;
        _root = new Grid { Background = p.Paper };
        _root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(46) });
        _root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(48) });
        _root.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        _root.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });

        _header = new Border { Padding = new Thickness(24, 10, 24, 4), Background = p.Paper };
        Grid.SetRow(_header, 0);

        _nav = new Border
        {
            Padding = new Thickness(24, 4, 24, 10),
            Background = p.Paper,
            BorderBrush = p.Line,
            BorderThickness = new Thickness(0, 0, 0, 1),
        };
        Grid.SetRow(_nav, 1);

        _pageHost = Ui.VStack(16, new Thickness(40, 20, 40, 28));
        _pageHost.MaxWidth = 920;
        _pageHost.HorizontalAlignment = HorizontalAlignment.Stretch;

        _scroller = new ScrollViewer
        {
            Content = _pageHost,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
            Background = p.Paper,
        };
        Grid.SetRow(_scroller, 2);

        _dbBar = new Border
        {
            Background = p.AccentSoft,
            Padding = new Thickness(24, 8, 24, 9),
            Visibility = Visibility.Collapsed,
        };
        Grid.SetRow(_dbBar, 3);

        _modalLayer = new Grid { Visibility = Visibility.Collapsed };
        Grid.SetRowSpan(_modalLayer, 4);

        _toastLayer = new Grid
        {
            VerticalAlignment = VerticalAlignment.Bottom,
            HorizontalAlignment = HorizontalAlignment.Center,
            Margin = new Thickness(0, 0, 0, 26),
            IsHitTestVisible = true,
        };
        Grid.SetRowSpan(_toastLayer, 4);

        _root.Children.Add(_header);
        _root.Children.Add(_nav);
        _root.Children.Add(_scroller);
        _root.Children.Add(_dbBar);
        _root.Children.Add(_modalLayer);
        _root.Children.Add(_toastLayer);

        var newAccel = new KeyboardAccelerator { Key = VirtualKey.N, Modifiers = VirtualKeyModifiers.Control };
        newAccel.Invoked += (_, args) =>
        {
            args.Handled = true;
            if (_fatalMessage is null)
            {
                OpenAdd();
            }
        };
        _root.KeyboardAccelerators.Add(newAccel);

        var escAccel = new KeyboardAccelerator { Key = VirtualKey.Escape };
        escAccel.Invoked += (_, args) =>
        {
            if (_modal.Length > 0)
            {
                args.Handled = true;
                CloseModal();
            }
        };
        _root.KeyboardAccelerators.Add(escAccel);

        _window.Content = _root;
        _window.AppWindow.Title = WindowTitle;
        _window.AppWindow.Closing += OnWindowClosing;
        _window.AppWindow.Changed += OnWindowChanged;
        _window.Closed += (_, _) =>
        {
            _toastTimer.Stop();
            _geometryTimer.Stop();
        };

        RebuildHeaderShell();
        RebuildNavShell();
    }

    /// <summary>由 App 在窗口创建后调用一次。</summary>
    public async Task InitializeAsync()
    {
        _app.SnapshotChanged += OnSnapshotChanged;
        _app.ErrorOccurred += OnErrorOccurred;
        _app.OpenTodayRequested += BringToFront;
        _app.BackendExited += OnBackendExited;

        try
        {
            var iconPath = Path.Combine(AppContext.BaseDirectory, "Assets", "fleeting.ico");
            _tray = new TrayIcon(
                iconPath,
                BringToFront,
                () => { _ = _app.SendSafeAsync("toggle_desktop_card"); },
                () => { _ = QuitAsync(); },
                () => _app.Snapshot?.Settings.DesktopCard ?? false);
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"[tray] {ex}");
        }

        _card = new CardWindow(_app, _palette, BringToFront);

        if (!await _app.StartAsync())
        {
            ShowFatal("无法启动 Rust 后端。\n" + _app.StderrTail);
            return;
        }

        if (_startHidden)
        {
            try
            {
                _window.AppWindow.Hide();
            }
            catch
            {
                // 还没有显示过时隐藏失败可以忽略。
            }
        }
    }

    public void BringToFront()
    {
        if (!this.DispatcherQueue.HasThreadAccess)
        {
            this.DispatcherQueue.TryEnqueue(BringToFront);
            return;
        }
        if (_fatalMessage is null)
        {
            _activeTab = "today";
            _pendingResetScroll = true;
        }
        ClearOverlay();
        try
        {
            _window.AppWindow.Show();
            var presenter = _window.AppWindow.Presenter as OverlappedPresenter;
            if (presenter is not null && presenter.State == OverlappedPresenterState.Minimized)
            {
                presenter.Restore();
            }
            _window.Activate();
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"[show] {ex}");
        }
        Render();
    }

    public void ShowFatal(string message)
    {
        if (!this.DispatcherQueue.HasThreadAccess)
        {
            this.DispatcherQueue.TryEnqueue(() => ShowFatal(message));
            return;
        }
        _fatalMessage = message;
        ClearOverlay();
        try
        {
            _window.AppWindow.Show();
            _window.Activate();
        }
        catch
        {
            // 忽略显示窗口时的问题，错误仍会显示在页面里。
        }
        Render();
    }

    private void OnBackendExited()
    {
        if (!_quitting && !_app.IsExiting)
        {
            ShowFatal("Rust 后端已退出。\n" + _app.StderrTail);
        }
    }

    private void OnErrorOccurred(string message)
    {
        ShowErrorToast(message);
    }

    private void OnSnapshotChanged(Snapshot snapshot)
    {
        _palette.Apply(snapshot.Phase);
        ApplyTitleBarColors();
        if (!_geometryApplied)
        {
            ApplyInitialGeometry(snapshot);
        }
        Render();
        _card?.Update(snapshot, true);
        UpdateTray(snapshot);
    }

    private void UpdateTray(Snapshot snapshot)
    {
        if (_tray is null)
        {
            return;
        }
        var text = snapshot.TrayCount > 0
            ? $"{snapshot.AppName} · {snapshot.TrayCount} 件要推进"
            : $"{snapshot.AppName} · 今天没有要推进的任务";
        _tray.SetTooltip(text);
    }

    private void ApplyTitleBarColors()
    {
        try
        {
            var tb = _window.AppWindow.TitleBar;
            var p = _palette;
            tb.BackgroundColor = p.Paper.Color;
            tb.ForegroundColor = p.Ink.Color;
            tb.ButtonBackgroundColor = p.Paper.Color;
            tb.ButtonForegroundColor = p.Ink.Color;
            tb.ButtonHoverBackgroundColor = p.Paper2.Color;
            tb.ButtonHoverForegroundColor = p.Ink.Color;
            tb.ButtonPressedBackgroundColor = p.Line.Color;
            tb.ButtonPressedForegroundColor = p.Ink.Color;
            tb.ButtonInactiveBackgroundColor = p.Paper.Color;
            tb.ButtonInactiveForegroundColor = p.Faint.Color;
        }
        catch
        {
            // 旧系统上标题栏颜色设置可能不可用。
        }
    }

    private void ApplyInitialGeometry(Snapshot snapshot)
    {
        _geometryApplied = true;
        _suppressGeometrySave = true;
        try
        {
            var hwnd = Win32Interop.GetWindowFromWindowId(_window.AppWindow.Id);
            var scale = GetDpiForWindow(hwnd) / 96.0;
            if (scale <= 0)
            {
                scale = 1;
            }
            var area = DisplayArea.GetFromWindowId(_window.AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
            int x, y, w, h;
            var saved = snapshot.Settings.MainWindow;
            if (saved is not null && saved.W > 300 && saved.H > 300)
            {
                w = (int)Math.Round(saved.W * scale);
                h = (int)Math.Round(saved.H * scale);
                x = (int)Math.Round(saved.X * scale);
                y = (int)Math.Round(saved.Y * scale);
            }
            else
            {
                h = (int)Math.Min(700 * scale, area.Height * 0.92);
                // 首次启动：有空间时把主窗口放在桌面卡片右侧，避免遮住卡片和标题栏。
                var cardRight = area.X + (int)Math.Round((26 + 336) * scale);
                var besideX = cardRight + (int)Math.Round(16 * scale);
                var besideWidth = area.X + area.Width - besideX - (int)Math.Round(16 * scale);
                if (snapshot.Settings.DesktopCard && besideWidth >= (int)Math.Round(760 * scale))
                {
                    w = Math.Min((int)Math.Round(1120 * scale), besideWidth);
                    x = besideX;
                }
                else
                {
                    w = (int)Math.Min(1120 * scale, area.Width * 0.92);
                    x = area.X + (area.Width - w) / 2;
                }
                y = area.Y + (area.Height - h) / 2;
            }
            w = Math.Max(w, (int)(760 * scale));
            h = Math.Max(h, (int)(520 * scale));
            w = Math.Min(w, area.Width);
            h = Math.Min(h, area.Height);
            x = Math.Clamp(x, area.X, Math.Max(area.X, area.X + area.Width - w));
            y = Math.Clamp(y, area.Y, Math.Max(area.Y, area.Y + area.Height - h));
            _window.AppWindow.MoveAndResize(new RectInt32(x, y, w, h));
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"[geometry] {ex}");
        }
        finally
        {
            _suppressGeometrySave = false;
        }
    }

    private void OnWindowChanged(AppWindow sender, AppWindowChangedEventArgs args)
    {
        if (!_geometryApplied || _suppressGeometrySave || _quitting)
        {
            return;
        }
        if (args.DidPositionChange || args.DidSizeChange)
        {
            _geometryTimer.Stop();
            _geometryTimer.Start();
        }
    }

    private void SaveGeometry()
    {
        try
        {
            var hwnd = Win32Interop.GetWindowFromWindowId(_window.AppWindow.Id);
            var scale = GetDpiForWindow(hwnd) / 96.0;
            if (scale <= 0)
            {
                scale = 1;
            }
            var pos = _window.AppWindow.Position;
            var size = _window.AppWindow.Size;
            _ = _app.SendQuietAsync("save_main_geometry", new
            {
                x = (float)(pos.X / scale),
                y = (float)(pos.Y / scale),
                w = (float)(size.Width / scale),
                h = (float)(size.Height / scale),
            });
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"[geometry-save] {ex}");
        }
    }

    private void OnWindowClosing(AppWindow sender, AppWindowClosingEventArgs args)
    {
        if (_quitting)
        {
            return;
        }
        if (_app.Snapshot?.Settings.CloseToTray == true)
        {
            args.Cancel = true;
            sender.Hide();
            _card?.Hide();
            return;
        }
        args.Cancel = true;
        _ = QuitAsync();
    }

    public async Task QuitAsync()
    {
        if (_quitting)
        {
            return;
        }
        _quitting = true;
        _toastTimer.Stop();
        _geometryTimer.Stop();
        try
        {
            _tray?.Dispose();
            _tray = null;
        }
        catch
        {
            // 托盘已经消失时忽略。
        }
        try
        {
            _card?.Close();
            _card = null;
        }
        catch
        {
            // 卡片可能已经关闭。
        }
        try
        {
            _window.Close();
        }
        catch
        {
            // 忽略。
        }
        await _app.ShutdownAsync();
    }

    // ---------- 外壳 ----------

    private void Render()
    {
        var snapshot = _app.Snapshot;
        if (_fatalMessage is not null)
        {
            RenderFatalPage();
            return;
        }
        if (snapshot is null)
        {
            return;
        }
        RebuildHeaderShell(snapshot);
        RebuildNavShell(snapshot);
        RenderPage(snapshot);
        RenderToast(snapshot);
        RebuildDbBar(snapshot);
    }

    private void RebuildHeaderShell()
    {
        RebuildHeaderShell(_app.Snapshot);
    }

    private void RebuildHeaderShell(Snapshot? snapshot)
    {
        var p = _palette;
        _header.Background = p.Paper;
        _header.Child = null;
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var left = Ui.HStack(10);
        var brand = new Border
        {
            Width = 26,
            Height = 26,
            CornerRadius = new CornerRadius(8),
            Background = p.Jade,
            Child = Ui.Text("流", 14, p.OnAccent, FontWeights.Bold, align: TextAlignment.Center),
        };
        left.Children.Add(brand);
        left.Children.Add(Ui.Text(WindowTitle, 16, p.Ink, FontWeights.SemiBold));
        left.Children.Add(Ui.Text("销售流程待办", 11, p.Muted));

        var right = Ui.HStack(10);
        var saved = Ui.HStack(5);
        saved.Children.Add(new Border
        {
            Width = 6,
            Height = 6,
            CornerRadius = new CornerRadius(999),
            Background = p.Jade,
        });
        saved.Children.Add(Ui.Text("已保存到本机", 11, p.Muted));
        right.Children.Add(saved);
        if (snapshot is not null)
        {
            var cardOn = snapshot.Settings.DesktopCard;
            right.Children.Add(Ui.Btn(
                p,
                "钉在桌面",
                () => { _ = _app.SendSafeAsync("toggle_desktop_card"); },
                BtnKind.Chip,
                Symbol.Pin,
                selected: cardOn,
                height: 30,
                tooltip: cardOn ? "隐藏桌面卡片" : "在桌面显示今日卡片"));
        }

        Grid.SetColumn(right, 1);
        grid.Children.Add(left);
        grid.Children.Add(right);
        _header.Child = grid;
    }

    private void RebuildNavShell()
    {
        RebuildNavShell(_app.Snapshot);
    }

    private void RebuildNavShell(Snapshot? snapshot)
    {
        var p = _palette;
        _nav.Background = p.Paper;
        _nav.BorderBrush = p.Line;
        _nav.Child = null;
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var tabs = Ui.HStack(4);
        foreach (var (key, label) in new[] { ("today", "今天"), ("all", "全部"), ("review", "回顾"), ("flows", "流程") })
        {
            tabs.Children.Add(Ui.Btn(
                p,
                label,
                () => SwitchTab(key),
                BtnKind.Nav,
                selected: _activeTab == key,
                height: 34));
        }

        var actions = Ui.HStack(8);
        actions.Children.Add(Ui.Btn(
            p,
            null,
            () => OpenAdd("reminder"),
            BtnKind.Icon,
            Symbol.Clock,
            width: 34,
            height: 34,
            tooltip: "添加提醒"));
        actions.Children.Add(Ui.Btn(
            p,
            null,
            OpenSettings,
            BtnKind.Icon,
            Symbol.Setting,
            width: 34,
            height: 34,
            tooltip: "设置"));
        actions.Children.Add(Ui.Btn(
            p,
            "新建",
            () => OpenAdd(),
            BtnKind.Primary,
            Symbol.Add,
            height: 34,
            tooltip: "新建任务或提醒（Ctrl+N）"));

        Grid.SetColumn(actions, 1);
        grid.Children.Add(tabs);
        grid.Children.Add(actions);
        _nav.Child = grid;
    }

    private void RebuildDbBar(Snapshot snapshot)
    {
        var p = _palette;
        _dbBar.Background = p.AccentSoft;
        _dbBar.Child = null;
        if (string.IsNullOrWhiteSpace(snapshot.DbError))
        {
            _dbBar.Visibility = Visibility.Collapsed;
            return;
        }
        _dbBar.Visibility = Visibility.Visible;
        _dbBar.Child = Ui.Text("数据库提示：" + snapshot.DbError + "（详情见日志）", 11.5, p.AccentDeep, wrap: TextWrapping.Wrap);
    }

    private void SwitchTab(string tab)
    {
        _activeTab = tab;
        _pendingResetScroll = true;
        ClearOverlay();
        Render();
    }

    // ---------- 页面 ----------

    private void RenderPage(Snapshot snapshot)
    {
        var offset = _pendingResetScroll ? 0.0 : _scroller.VerticalOffset;
        _pendingResetScroll = false;
        _pageHost.Children.Clear();

        switch (_activeTab)
        {
            case "all":
                BuildAllPage(snapshot);
                break;
            case "review":
                BuildReviewPage(snapshot);
                break;
            case "flows":
                BuildFlowsPage(snapshot);
                break;
            default:
                BuildTodayPage(snapshot);
                break;
        }

        this.DispatcherQueue.TryEnqueue(() => _scroller.ChangeView(null, offset, null, true));
    }

    private void RenderFatalPage()
    {
        _pageHost.Children.Clear();
        _dbBar.Visibility = Visibility.Collapsed;
        var p = _palette;
        var card = Ui.Card(p, new Thickness(24, 22, 24, 22));
        card.Background = p.Paper2;
        var stack = Ui.VStack(10);
        stack.Children.Add(Ui.Text("出了点问题", 20, p.Ink, FontWeights.SemiBold));
        stack.Children.Add(Ui.Text(_fatalMessage ?? "未知错误", 12.5, p.Ink2, wrap: TextWrapping.Wrap));
        var tail = _app.StderrTail;
        if (!string.IsNullOrWhiteSpace(tail))
        {
            stack.Children.Add(Ui.Divider(p));
            stack.Children.Add(Ui.Text(tail, 10.5, p.Muted, wrap: TextWrapping.Wrap));
        }
        var buttons = Ui.HStack(8);
        buttons.Children.Add(Ui.Btn(p, "退出", () => { _ = QuitAsync(); }, BtnKind.Primary));
        stack.Children.Add(buttons);
        card.Child = stack;
        _pageHost.Children.Add(card);
    }

    private Grid PageHeader(string title, string subtitle, FrameworkElement? right = null)
    {
        var p = _palette;
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var left = Ui.VStack(2);
        left.Children.Add(Ui.Text(title, 28, p.Ink, FontWeights.Bold));
        left.Children.Add(Ui.Text(subtitle, 11.5, p.Muted));
        grid.Children.Add(left);
        if (right is not null)
        {
            Grid.SetColumn(right, 1);
            right.VerticalAlignment = VerticalAlignment.Center;
            grid.Children.Add(right);
        }
        return grid;
    }

    private Grid SectionHeader(string title, int count, string? hint = null)
    {
        var p = _palette;
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var left = Ui.HStack(7);
        left.Children.Add(Ui.Text(title, 13, p.Ink, FontWeights.SemiBold));
        left.Children.Add(Ui.Pill(p, count.ToString(), p.Paper2, p.Muted, 10.5));
        grid.Children.Add(left);
        if (!string.IsNullOrEmpty(hint))
        {
            var hintText = Ui.Text(hint, 10.5, p.Muted);
            hintText.HorizontalAlignment = HorizontalAlignment.Right;
            Grid.SetColumn(hintText, 1);
            grid.Children.Add(hintText);
        }
        return grid;
    }

    // ---------- 今天 ----------

    private void BuildTodayPage(Snapshot snapshot)
    {
        var p = _palette;
        var today = snapshot.Today;

        _pageHost.Children.Add(PageHeader("今天", today.DateLabel, Ui.Text(today.Summary, 11.5, p.Muted)));

        if (!string.IsNullOrWhiteSpace(snapshot.BriefBanner))
        {
            _pageHost.Children.Add(BuildBriefBanner(snapshot.BriefBanner));
        }

        _pageHost.Children.Add(SectionHeader("要推进的", today.TaskCount, "点圆圈 = 完成当前步骤"));
        if (today.Tasks.Count == 0)
        {
            _pageHost.Children.Add(BuildEmptyTasks(snapshot));
        }
        else
        {
            for (var i = 0; i < today.Tasks.Count; i++)
            {
                _pageHost.Children.Add(BuildTaskCard(today.Tasks[i], i == 0));
            }
        }

        _pageHost.Children.Add(SectionHeader("今天的提醒", today.ReminderCount, "到点会弹系统通知"));
        if (today.Reminders.Count == 0)
        {
            var empty = Ui.Text("今天没有提醒，可以在下面添加一条。", 11.5, p.Muted);
            empty.Margin = new Thickness(2, 2, 0, 0);
            _pageHost.Children.Add(empty);
        }
        else
        {
            _pageHost.Children.Add(BuildReminderList(today.Reminders));
        }

        _pageHost.Children.Add(BuildAddBar());
    }

    private Border BuildBriefBanner(string text)
    {
        var p = _palette;
        var card = new Border
        {
            Background = p.AmberSoft,
            CornerRadius = new CornerRadius(12),
            Padding = new Thickness(14, 10, 10, 10),
        };
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var icon = Ui.Text("☀", 15, p.Amber, FontWeights.SemiBold);
        icon.Margin = new Thickness(0, 0, 10, 0);
        icon.VerticalAlignment = VerticalAlignment.Top;
        var body = Ui.Text(text, 12, p.Ink2, wrap: TextWrapping.Wrap);
        body.VerticalAlignment = VerticalAlignment.Center;

        var actions = Ui.HStack(2);
        actions.Children.Add(Ui.Btn(p, "稍后", () => { _ = _app.SendSafeAsync("snooze_brief"); }, BtnKind.Subtle, fontSize: 11, height: 28));
        actions.Children.Add(Ui.Btn(p, null, () => { _ = _app.SendSafeAsync("dismiss_brief"); }, BtnKind.Icon, Symbol.Cancel, width: 28, height: 28, tooltip: "今天不再提示"));

        grid.Children.Add(icon);
        Grid.SetColumn(body, 1);
        grid.Children.Add(body);
        Grid.SetColumn(actions, 2);
        grid.Children.Add(actions);
        card.Child = grid;
        return card;
    }

    private Border BuildEmptyTasks(Snapshot snapshot)
    {
        var p = _palette;
        var card = Ui.Card(p, new Thickness(20, 24, 20, 24), background: p.Paper2);
        var stack = Ui.VStack(9);
        stack.HorizontalAlignment = HorizontalAlignment.Center;
        stack.Children.Add(Ui.Text("今天没有要推进的任务", 14, p.Ink, FontWeights.SemiBold, align: TextAlignment.Center));
        stack.Children.Add(Ui.Text("新建一个流程任务，或者先定义一条流程。", 11, p.Muted, wrap: TextWrapping.Wrap, align: TextAlignment.Center));
        var hasFlows = snapshot.Flows.Count > 0;
        var button = Ui.Btn(
            p,
            hasFlows ? "新建流程任务" : "先创建一个流程",
            hasFlows ? () => OpenAdd("flow") : () => OpenFlowEditor(null),
            BtnKind.Primary,
            Symbol.Add,
            height: 34);
        button.HorizontalAlignment = HorizontalAlignment.Center;
        stack.Children.Add(button);
        card.Child = stack;
        return card;
    }

    private Border BuildReminderList(List<ReminderView> reminders)
    {
        var p = _palette;
        var card = Ui.Card(p, new Thickness(8, 4, 8, 4), radius: 14);
        var stack = Ui.VStack(0);
        for (var i = 0; i < reminders.Count; i++)
        {
            var reminder = reminders[i];
            var row = new Grid
            {
                Padding = new Thickness(6, 7, 4, 7),
            };
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            var circle = CircleButton(false, () => { _ = _app.SendSafeAsync("complete_reminder", new { id = reminder.Id }); });
            circle.Margin = new Thickness(0, 0, 10, 0);
            var time = Ui.Text(reminder.TimeLabel, 12, reminder.Passed ? p.AccentDeep : p.Ink2, FontWeights.SemiBold);
            time.Width = 64;
            time.Margin = new Thickness(0, 0, 8, 0);
            var title = Ui.Text(reminder.Title, 13, reminder.Passed ? p.Muted : p.Ink, wrap: TextWrapping.Wrap);
            var repeat = Ui.Pill(
                p,
                reminder.RepeatLabel,
                reminder.RepeatKey == "once" ? p.Paper2 : p.JadeSoft,
                reminder.RepeatKey == "once" ? p.Muted : p.Jade,
                10);
            repeat.Margin = new Thickness(8, 0, 4, 0);
            var delete = Ui.Btn(p, null, () => { _ = _app.SendSafeAsync("delete_reminder", new { id = reminder.Id }); }, BtnKind.Icon, Symbol.Delete, width: 28, height: 28, tooltip: "删除提醒");

            row.Children.Add(circle);
            Grid.SetColumn(time, 1);
            row.Children.Add(time);
            Grid.SetColumn(title, 2);
            row.Children.Add(title);
            Grid.SetColumn(repeat, 3);
            row.Children.Add(repeat);
            Grid.SetColumn(delete, 4);
            row.Children.Add(delete);
            stack.Children.Add(row);
            if (i < reminders.Count - 1)
            {
                stack.Children.Add(Ui.Divider(p));
            }
        }
        card.Child = stack;
        return card;
    }

    private Button BuildAddBar()
    {
        var p = _palette;
        var button = Ui.Btn(p, "添加任务或提醒，回车保存", () => OpenAdd(), BtnKind.AddBar, Symbol.Add, height: 46, tooltip: "快捷键 Ctrl + N");
        button.HorizontalAlignment = HorizontalAlignment.Stretch;
        button.HorizontalContentAlignment = HorizontalAlignment.Left;
        return button;
    }

    private Border BuildTaskCard(TaskView task, bool big)
    {
        var p = _palette;
        var card = new Border
        {
            Background = p.Card,
            BorderBrush = task.Pulse ? p.Accent : p.Line,
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(14),
            Padding = new Thickness(0),
        };
        var outer = new Grid();
        outer.RowDefinitions.Add(new RowDefinition { Height = new GridLength(3) });
        outer.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        var stripe = new Border
        {
            Background = big ? p.Accent : p.Transparent,
            CornerRadius = new CornerRadius(13, 13, 0, 0),
        };
        outer.Children.Add(stripe);

        var content = new Grid
        {
            Padding = big ? new Thickness(14, 10, 14, 12) : new Thickness(11, 8, 12, 9),
        };
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        content.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var done = CircleButton(big, () => { _ = _app.SendSafeAsync("advance_task", new { id = task.Id }); });
        done.Margin = new Thickness(0, 2, 12, 0);
        done.VerticalAlignment = VerticalAlignment.Top;
        Grid.SetColumn(done, 0);

        var center = Ui.VStack(big ? 5 : 3);
        var meta = Ui.HStack(7);
        meta.Children.Add(Ui.Pill(p, $"P{task.Priority}", big ? p.Accent : p.Paper2, big ? p.OnAccent : p.Muted, 9.5));
        meta.Children.Add(Ui.Text(task.FlowName, 10.5, p.Muted, trim: true, maxWidth: big ? 260 : 220));
        meta.Children.Add(Ui.Pill(p, $"第 {task.StepNo}/{task.StepTotal} 步", p.Paper2, p.Muted, 9.5));
        center.Children.Add(meta);
        center.Children.Add(Ui.Text(task.Title, big ? 19 : 14.5, p.Ink, FontWeights.SemiBold, wrap: TextWrapping.Wrap));

        if (task.Next is not null)
        {
            var next = Ui.HStack(6);
            next.Children.Add(Ui.Text("下一步", 10.5, p.Muted));
            next.Children.Add(Ui.Pill(p, task.Next.Name, p.JadeSoft, p.Jade, 10.5));
            next.Children.Add(Ui.Pill(p, $"给 {task.Next.DurationLabel}", p.JadeSoft, p.Jade, 10.5));
            center.Children.Add(next);
        }
        Grid.SetColumn(center, 1);

        var right = Ui.VStack(4);
        right.HorizontalAlignment = HorizontalAlignment.Right;
        right.VerticalAlignment = VerticalAlignment.Top;
        right.Children.Add(BuildDueButton(task));
        if (!string.IsNullOrWhiteSpace(task.Remaining))
        {
            var hint = Ui.Text(task.Overdue ? task.DueLabel : task.Remaining, 10, task.Overdue ? p.AccentDeep : p.Muted);
            hint.HorizontalAlignment = HorizontalAlignment.Right;
            hint.Margin = new Thickness(0, 0, 2, 0);
            right.Children.Add(hint);
        }
        Grid.SetColumn(right, 2);

        content.Children.Add(done);
        content.Children.Add(center);
        content.Children.Add(right);
        Grid.SetRow(content, 1);
        outer.Children.Add(content);
        card.Child = outer;
        return card;
    }

    private Button BuildDueButton(TaskView task)
    {
        var p = _palette;
        var bg = task.Overdue ? p.AccentSoft : p.AmberSoft;
        var fg = task.Overdue ? p.AccentDeep : p.Amber;
        var text = task.Overdue ? task.OverdueShort : task.DueLabel;
        var button = new Button
        {
            Content = Ui.Text(text, 10.5, fg, FontWeights.SemiBold),
            Background = bg,
            BorderThickness = new Thickness(0),
            CornerRadius = new CornerRadius(999),
            Padding = new Thickness(9, 4, 9, 5),
            MinHeight = 0,
            MinWidth = 0,
            UseSystemFocusVisuals = false,
            VerticalAlignment = VerticalAlignment.Center,
        };
        ToolTipService.SetToolTip(button, "点开更多操作");
        button.Resources["ButtonBackgroundPointerOver"] = bg;
        button.Resources["ButtonBackgroundPressed"] = bg;
        button.Resources["ButtonForegroundPointerOver"] = fg;
        button.Resources["ButtonForegroundPressed"] = fg;
        button.Resources["ButtonBorderBrushPointerOver"] = bg;
        button.Resources["ButtonBorderBrushPressed"] = bg;

        var flyout = new MenuFlyout();
        var postpone = new MenuFlyoutItem { Text = "延后 1 小时" };
        postpone.Click += (_, _) => { _ = _app.SendSafeAsync("postpone_task", new { id = task.Id, kind = "hour" }); };
        flyout.Items.Add(postpone);
        var tomorrow = new MenuFlyoutItem { Text = "改到明天 10:00" };
        tomorrow.Click += (_, _) => { _ = _app.SendSafeAsync("postpone_task", new { id = task.Id, kind = "tomorrow" }); };
        flyout.Items.Add(tomorrow);
        var restart = new MenuFlyoutItem { Text = "按当前步骤重新计时" };
        restart.Click += (_, _) => { _ = _app.SendSafeAsync("postpone_task", new { id = task.Id, kind = "restart" }); };
        flyout.Items.Add(restart);
        flyout.Items.Add(new MenuFlyoutSeparator());
        var delete = new MenuFlyoutItem { Text = "删除这个任务" };
        delete.Click += (_, _) => { _ = _app.SendSafeAsync("delete_task", new { id = task.Id }); };
        flyout.Items.Add(delete);
        button.Flyout = flyout;
        return button;
    }

    private Button CircleButton(bool big, Action onClick)
    {
        var p = _palette;
        var button = Ui.Btn(
            p,
            null,
            onClick,
            BtnKind.Icon,
            big ? Symbol.Accept : null,
            width: big ? 38 : 24,
            height: big ? 38 : 24,
            tooltip: "完成当前步骤");
        button.CornerRadius = new CornerRadius(999);
        button.BorderThickness = new Thickness(big ? 1.5 : 1);
        button.BorderBrush = big ? p.Accent : p.LineStrong;
        button.Background = big ? p.Card : p.Transparent;
        button.Padding = new Thickness(0);
        button.Resources["ButtonBackgroundPointerOver"] = big ? p.AccentSoft : p.Paper2;
        button.Resources["ButtonBackgroundPressed"] = p.AccentSoft;
        button.Resources["ButtonBorderBrushPointerOver"] = p.Accent;
        button.Resources["ButtonBorderBrushPressed"] = p.Accent;
        button.Resources["ButtonForegroundPointerOver"] = p.Accent;
        if (big)
        {
            button.Content = new SymbolIcon(Symbol.Accept) { Foreground = p.Accent };
        }
        else
        {
            button.Content = new Border
            {
                Width = 10,
                Height = 10,
                CornerRadius = new CornerRadius(999),
                BorderBrush = p.LineStrong,
                BorderThickness = new Thickness(1),
                Background = p.Transparent,
            };
        }
        return button;
    }

    // ---------- 全部 ----------

    private void BuildAllPage(Snapshot snapshot)
    {
        var p = _palette;
        var all = snapshot.All;
        _pageHost.Children.Add(PageHeader("全部", "进行中与已完成的流程任务"));

        _pageHost.Children.Add(SectionHeader("进行中", all.Active.Count, "按到期时间排序"));
        if (all.Active.Count == 0)
        {
            var card = Ui.Card(p, new Thickness(18, 18, 18, 18), background: p.Paper2);
            card.Child = Ui.Text("没有进行中的任务。", 12, p.Muted, align: TextAlignment.Center);
            _pageHost.Children.Add(card);
        }
        else
        {
            foreach (var task in all.Active)
            {
                _pageHost.Children.Add(BuildTaskCard(task, false));
            }
        }

        _pageHost.Children.Add(SectionHeader("已完成", all.DoneCount, "完成后仍可恢复"));
        if (all.Done.Count == 0)
        {
            var card = Ui.Card(p, new Thickness(18, 18, 18, 18), background: p.Paper2);
            card.Child = Ui.Text("还没有完成的任务。", 12, p.Muted, align: TextAlignment.Center);
            _pageHost.Children.Add(card);
        }
        else
        {
            foreach (var done in all.Done)
            {
                _pageHost.Children.Add(BuildDoneRow(done));
            }
        }
    }

    private Border BuildDoneRow(DoneView done)
    {
        var p = _palette;
        var card = Ui.Card(p, new Thickness(12, 9, 10, 9), radius: 12);
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var check = new Border
        {
            Width = 24,
            Height = 24,
            CornerRadius = new CornerRadius(999),
            Background = p.JadeSoft,
            Margin = new Thickness(0, 0, 11, 0),
            VerticalAlignment = VerticalAlignment.Center,
            Child = new SymbolIcon(Symbol.Accept) { Foreground = p.Jade },
        };
        grid.Children.Add(check);

        var texts = Ui.VStack(1);
        texts.Children.Add(Ui.Text(done.Title, 13, p.Muted, FontWeights.SemiBold, wrap: TextWrapping.Wrap));
        texts.Children.Add(Ui.Text($"{done.FlowName} · 共 {done.Steps} 步 · 完成于 {done.CompletedLabel}", 10.5, p.Faint, trim: true));
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);

        var restore = Ui.Btn(p, "恢复", () => { _ = _app.SendSafeAsync("restore_task", new { id = done.Id }); }, BtnKind.Ghost, fontSize: 11, height: 30);
        Grid.SetColumn(restore, 2);
        grid.Children.Add(restore);
        card.Child = grid;
        return card;
    }

    // ---------- 回顾 ----------

    private void BuildReviewPage(Snapshot snapshot)
    {
        var p = _palette;
        var review = snapshot.Review;

        var combo = Ui.Combo(p, review.Ranges.Select(r => r.Label), Math.Max(0, review.Ranges.FindIndex(r => r.Key == review.Range)), 12);
        combo.Width = 140;
        combo.SelectionChanged += (_, _) =>
        {
            if (combo.SelectedIndex >= 0 && combo.SelectedIndex < review.Ranges.Count)
            {
                var key = review.Ranges[combo.SelectedIndex].Key;
                if (key != review.Range)
                {
                    _ = _app.SendSafeAsync("set_review_range", new { range = key });
                }
            }
        };
        _pageHost.Children.Add(PageHeader("回顾", "每天完成了哪些事", combo));

        if (review.Empty)
        {
            var card = Ui.Card(p, new Thickness(18, 25, 18, 25), background: p.Paper2);
            var stack = Ui.VStack(6);
            stack.Children.Add(Ui.Text("这段时间还没有完成记录", 13, p.Muted, FontWeights.SemiBold, align: TextAlignment.Center));
            stack.Children.Add(Ui.Text("点掉任务的圆圈或处理提醒后，会自动记在这里。", 11, p.Faint, wrap: TextWrapping.Wrap, align: TextAlignment.Center));
            card.Child = stack;
            _pageHost.Children.Add(card);
            return;
        }

        _pageHost.Children.Add(Ui.Text(review.Summary, 11.5, p.Muted, wrap: TextWrapping.Wrap));
        foreach (var day in review.Days)
        {
            var section = Ui.VStack(7);
            var head = Ui.HStack(7);
            head.Children.Add(Ui.Text(day.Label, 12.5, p.Ink, FontWeights.SemiBold));
            head.Children.Add(Ui.Pill(p, day.Count.ToString(), p.Paper2, p.Muted, 10));
            section.Children.Add(head);

            var card = Ui.Card(p, new Thickness(12, 6, 12, 6), radius: 12);
            var rows = Ui.VStack(0);
            for (var i = 0; i < day.Entries.Count; i++)
            {
                var entry = day.Entries[i];
                var grid = new Grid { Padding = new Thickness(0, 8, 0, 8) };
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(52) });
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });

                var time = Ui.Text(entry.TimeLabel, 11, p.Muted);
                grid.Children.Add(time);

                var (bg, fg) = entry.Kind switch
                {
                    "task" => (p.JadeSoft, p.Jade),
                    "reminder" => (p.AccentSoft, p.AccentDeep),
                    _ => (p.Paper2, p.Muted),
                };
                var pill = Ui.Pill(p, entry.KindLabel, bg, fg, 9.5);
                pill.Margin = new Thickness(0, 0, 10, 0);
                pill.VerticalAlignment = VerticalAlignment.Center;
                Grid.SetColumn(pill, 1);
                grid.Children.Add(pill);

                var texts = Ui.VStack(1);
                texts.Children.Add(Ui.Text(entry.Title, 12.5, p.Ink, wrap: TextWrapping.Wrap));
                if (!string.IsNullOrWhiteSpace(entry.Detail))
                {
                    texts.Children.Add(Ui.Text(entry.Detail, 10.5, p.Muted, trim: true));
                }
                Grid.SetColumn(texts, 2);
                grid.Children.Add(texts);
                rows.Children.Add(grid);
                if (i < day.Entries.Count - 1)
                {
                    rows.Children.Add(Ui.Divider(p));
                }
            }
            card.Child = rows;
            section.Children.Add(card);
            _pageHost.Children.Add(section);
        }
    }

    // ---------- 流程 ----------

    private void BuildFlowsPage(Snapshot snapshot)
    {
        var p = _palette;
        var newButton = Ui.Btn(p, "新建流程", () => OpenFlowEditor(null), BtnKind.Primary, Symbol.Add, height: 34);
        _pageHost.Children.Add(PageHeader("流程", "步骤、先后与每步给多久，由你定义", newButton));

        if (snapshot.Flows.Count == 0)
        {
            var card = Ui.Card(p, new Thickness(20, 26, 20, 26), background: p.Paper2);
            var stack = Ui.VStack(8);
            stack.Children.Add(Ui.Text("还没有流程", 14, p.Ink, FontWeights.SemiBold, align: TextAlignment.Center));
            stack.Children.Add(Ui.Text("比如「年度续约流程」：确认需求 → 提交报价审批 → 发送合同 → 确认到账。", 11.5, p.Muted, wrap: TextWrapping.Wrap, align: TextAlignment.Center));
            var button = Ui.Btn(p, "创建第一个流程", () => OpenFlowEditor(null), BtnKind.Primary, Symbol.Add);
            button.HorizontalAlignment = HorizontalAlignment.Center;
            stack.Children.Add(button);
            card.Child = stack;
            _pageHost.Children.Add(card);
            return;
        }

        foreach (var flow in snapshot.Flows)
        {
            _pageHost.Children.Add(BuildFlowCard(flow));
        }
    }

    private Border BuildFlowCard(FlowView flow)
    {
        var p = _palette;
        var card = Ui.Card(p, new Thickness(16, 13, 16, 14));
        var stack = Ui.VStack(10);

        var head = new Grid();
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var texts = Ui.VStack(2);
        texts.Children.Add(Ui.Text(flow.Name, 15.5, p.Ink, FontWeights.SemiBold, wrap: TextWrapping.Wrap));
        texts.Children.Add(Ui.Text(flow.Meta, 10.5, p.Muted, trim: true));
        head.Children.Add(texts);
        var edit = Ui.Btn(p, "编辑", () => OpenFlowEditor(flow), BtnKind.Ghost, fontSize: 11.5, height: 30);
        Grid.SetColumn(edit, 1);
        edit.VerticalAlignment = VerticalAlignment.Top;
        head.Children.Add(edit);
        stack.Children.Add(head);

        var steps = Ui.Wrap(7, 7);
        for (var i = 0; i < flow.Steps.Count; i++)
        {
            var step = flow.Steps[i];
            var chipRow = Ui.HStack(6);
            chipRow.Children.Add(Ui.Text((i + 1).ToString(), 10, p.Faint, FontWeights.SemiBold));
            chipRow.Children.Add(Ui.Text(step.Name, 11, i == flow.Steps.Count - 1 ? p.Jade : p.Ink2, i == flow.Steps.Count - 1 ? FontWeights.SemiBold : null, trim: true, maxWidth: 150));
            chipRow.Children.Add(Ui.Text(step.DurationLabel, 10, p.Muted));
            var chip = new Border
            {
                Background = p.Paper2,
                CornerRadius = new CornerRadius(9),
                Padding = new Thickness(9, 5, 10, 5),
                Child = chipRow,
            };
            steps.Children.Add(chip);
        }
        stack.Children.Add(steps);
        card.Child = stack;
        return card;
    }

    // ---------- 弹层 ----------

    private void ClearOverlay()
    {
        _modal = "";
        _previewVersion++;
        _remPreviewText = null;
        _addBusy = false;
        _flowError = null;
        _addError = null;
        _modalLayer.Visibility = Visibility.Collapsed;
        _modalLayer.Children.Clear();
    }

    private void CloseModal()
    {
        ClearOverlay();
    }

    private void OpenAdd(string? mode = null)
    {
        var snapshot = _app.Snapshot;
        if (snapshot is null || _fatalMessage is not null)
        {
            return;
        }
        ClearOverlay();
        _modal = "add";
        _addMode = mode ?? (snapshot.Flows.Count > 0 ? "flow" : "reminder");
        _addTitle = "";
        _addError = null;
        _addFlowId = snapshot.Flows.FirstOrDefault()?.Id;
        _remRepeat = "once";
        var next = DateTime.Now.AddMinutes(15);
        _remMinute = next.Minute - (next.Minute % 5);
        _remHour = next.Hour;
        _remDate = next.ToString("yyyy-MM-dd");
        BuildAddModal();
    }

    private void BuildAddModal()
    {
        var snapshot = _app.Snapshot;
        if (snapshot is null)
        {
            return;
        }
        var p = _palette;
        var body = Ui.VStack(11);

        var header = new Grid();
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var heading = Ui.VStack(2);
        heading.Children.Add(Ui.Text("新建", 18, p.Ink, FontWeights.SemiBold));
        heading.Children.Add(Ui.Text("把要做的事记下来，后面的时间安排交给后端。", 11, p.Muted));
        header.Children.Add(heading);
        var close = Ui.Btn(p, null, CloseModal, BtnKind.Icon, Symbol.Cancel, width: 30, height: 30, tooltip: "关闭");
        Grid.SetColumn(close, 1);
        close.VerticalAlignment = VerticalAlignment.Top;
        header.Children.Add(close);
        body.Children.Add(header);

        var titleBox = Ui.Input(p, "要做什么？例如：恒远物流 · 车队管理系统", _addTitle);
        titleBox.MaxLength = 40;
        titleBox.TextChanged += (_, _) => _addTitle = titleBox.Text;
        titleBox.KeyDown += (_, e) =>
        {
            if (e.Key == VirtualKey.Enter)
            {
                e.Handled = true;
                SubmitAdd();
            }
        };
        body.Children.Add(titleBox);

        var modes = Ui.HStack(6);
        modes.Children.Add(Ui.Btn(p, "按流程推进", () => { _addMode = "flow"; _addError = null; BuildAddModal(); }, BtnKind.Chip, selected: _addMode == "flow", fontSize: 11.5));
        modes.Children.Add(Ui.Btn(p, "普通提醒", () => { _addMode = "reminder"; _addError = null; BuildAddModal(); }, BtnKind.Chip, selected: _addMode == "reminder", fontSize: 11.5));
        body.Children.Add(modes);

        if (_addMode == "flow")
        {
            BuildAddFlowForm(body, snapshot);
        }
        else
        {
            BuildAddReminderForm(body);
        }

        if (_addError is not null)
        {
            body.Children.Add(Ui.Text(_addError, 11.5, p.AccentDeep, wrap: TextWrapping.Wrap));
        }

        var footer = new Grid();
        footer.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        footer.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var buttons = Ui.HStack(8);
        buttons.HorizontalAlignment = HorizontalAlignment.Right;
        buttons.Children.Add(Ui.Btn(p, "取消", CloseModal, BtnKind.Ghost));
        buttons.Children.Add(Ui.Btn(p, "添加", SubmitAdd, BtnKind.Primary));
        Grid.SetColumn(buttons, 1);
        footer.Children.Add(buttons);
        body.Children.Add(footer);

        ShowCenteredModal(body, 540);
    }

    private void BuildAddFlowForm(StackPanel body, Snapshot snapshot)
    {
        var p = _palette;
        if (snapshot.Flows.Count == 0)
        {
            var card = Ui.Card(p, new Thickness(12, 10, 12, 10), radius: 10, background: p.Paper2);
            var stack = Ui.VStack(8);
            stack.Children.Add(Ui.Text("还没有流程，先定义一个流程再新建任务。", 12, p.Ink2, wrap: TextWrapping.Wrap));
            stack.Children.Add(Ui.Btn(p, "去创建流程", () => { CloseModal(); OpenFlowEditor(null); }, BtnKind.Ghost, fontSize: 11.5));
            card.Child = stack;
            body.Children.Add(card);
            return;
        }

        var label = Ui.Text("选择流程", 11, p.Muted);
        label.Margin = new Thickness(0, 2, 0, 0);
        body.Children.Add(label);

        var chips = Ui.Wrap(7, 7);
        foreach (var flow in snapshot.Flows)
        {
            chips.Children.Add(Ui.Btn(
                p,
                flow.Name,
                () => { _addFlowId = flow.Id; _addError = null; BuildAddModal(); },
                BtnKind.Chip,
                selected: _addFlowId == flow.Id,
                fontSize: 11.5));
        }
        body.Children.Add(chips);

        var selected = snapshot.Flows.FirstOrDefault(f => f.Id == _addFlowId) ?? snapshot.Flows[0];
        _addFlowId = selected.Id;
        var info = Ui.Card(p, new Thickness(12, 10, 12, 10), radius: 10);
        var infoStack = Ui.VStack(3);
        if (selected.Steps.Count > 0)
        {
            var first = selected.Steps[0];
            infoStack.Children.Add(Ui.Text($"从第 1 步开始：{first.Name}（给 {first.DurationLabel}）", 12, p.Ink2, wrap: TextWrapping.Wrap));
            if (selected.Steps.Count > 1)
            {
                infoStack.Children.Add(Ui.Text($"后面还有 {selected.Steps.Count - 1} 步，会自动排好。", 11, p.Muted));
            }
        }
        else
        {
            infoStack.Children.Add(Ui.Text("这个流程还没有步骤，请先补充步骤。", 12, p.AccentDeep, wrap: TextWrapping.Wrap));
        }
        info.Child = infoStack;
        body.Children.Add(info);
    }

    private void BuildAddReminderForm(StackPanel body)
    {
        var p = _palette;
        var modeLabel = Ui.Text("提醒方式", 11, p.Muted);
        modeLabel.Margin = new Thickness(0, 2, 0, 0);
        body.Children.Add(modeLabel);

        var repeats = Ui.HStack(6);
        foreach (var (key, label) in new[] { ("once", "单次"), ("daily", "每天"), ("weekdays", "每个工作日") })
        {
            repeats.Children.Add(Ui.Btn(
                p,
                label,
                () => { _remRepeat = key; _addError = null; BuildAddModal(); },
                BtnKind.Chip,
                selected: _remRepeat == key,
                fontSize: 11.5));
        }
        body.Children.Add(repeats);

        if (_remRepeat == "once")
        {
            var dateLabel = Ui.Text("哪一天", 11, p.Muted);
            dateLabel.Margin = new Thickness(0, 2, 0, 0);
            body.Children.Add(dateLabel);
            var dates = Ui.HStack(6);
            for (var i = 0; i < 3; i++)
            {
                var date = DateTime.Today.AddDays(i);
                var key = date.ToString("yyyy-MM-dd");
                var label = i switch
                {
                    0 => "今天",
                    1 => "明天",
                    _ => "后天",
                };
                var caption = $"{label} {date:M月d日}";
                dates.Children.Add(Ui.Btn(
                    p,
                    caption,
                    () => { _remDate = key; _addError = null; BuildAddModal(); },
                    BtnKind.Chip,
                    selected: _remDate == key,
                    fontSize: 11.5));
            }
            body.Children.Add(dates);
        }

        var timeLabel = Ui.Text("几点（点开选择）", 11, p.Muted);
        timeLabel.Margin = new Thickness(0, 2, 0, 0);
        body.Children.Add(timeLabel);

        var quick = Ui.HStack(6);
        foreach (var (minutes, label) in new[] { (10, "10 分钟后"), (30, "30 分钟后"), (60, "1 小时后") })
        {
            quick.Children.Add(Ui.Btn(
                p,
                label,
                () =>
                {
                    var at = DateTime.Now.AddMinutes(minutes);
                    _remDate = at.ToString("yyyy-MM-dd");
                    _remHour = at.Hour;
                    _remMinute = at.Minute - (at.Minute % 5);
                    _remRepeat = "once";
                    _addError = null;
                    BuildAddModal();
                },
                BtnKind.Chip,
                fontSize: 10.5));
        }
        body.Children.Add(quick);

        var timeRow = Ui.HStack(8);
        var hours = Ui.Combo(p, Enumerable.Range(0, 24).Select(i => i.ToString("D2")), _remHour, 12);
        hours.Width = 78;
        hours.SelectionChanged += (_, _) =>
        {
            if (hours.SelectedIndex >= 0 && hours.SelectedIndex != _remHour)
            {
                _remHour = hours.SelectedIndex;
                _addError = null;
                BuildAddModal();
            }
        };
        timeRow.Children.Add(hours);
        var colon = Ui.Text(":", 14, p.Muted);
        timeRow.Children.Add(colon);
        var minutes5 = Enumerable.Range(0, 12).Select(i => (i * 5).ToString("D2")).ToList();
        var minuteIndex = Math.Max(0, minutes5.IndexOf(_remMinute.ToString("D2")));
        var mins = Ui.Combo(p, minutes5, minuteIndex, 12);
        mins.Width = 78;
        mins.SelectionChanged += (_, _) =>
        {
            if (mins.SelectedIndex >= 0 && mins.SelectedIndex * 5 != _remMinute)
            {
                _remMinute = mins.SelectedIndex * 5;
                _addError = null;
                BuildAddModal();
            }
        };
        timeRow.Children.Add(mins);
        body.Children.Add(timeRow);

        _remPreviewText = Ui.Text("正在计算…", 11.5, p.Muted, wrap: TextWrapping.Wrap);
        body.Children.Add(_remPreviewText);
        var version = ++_previewVersion;
        _ = RefreshPreviewAsync(version);
    }

    private async Task RefreshPreviewAsync(int version)
    {
        if (_modal != "add" || _addMode != "reminder")
        {
            return;
        }
        var input = new
        {
            title = _addTitle,
            repeat = _remRepeat,
            date = _remRepeat == "once" ? _remDate : null,
            time = $"{_remHour:D2}:{_remMinute:D2}",
        };
        try
        {
            var data = await _app.SendRawAsync("preview_reminder", input);
            if (version != _previewVersion || _modal != "add" || _addMode != "reminder" || _remPreviewText is null)
            {
                return;
            }
            var preview = data.Deserialize<ReminderPreviewView>(_app.JsonOptions);
            if (preview is null)
            {
                return;
            }
            _remPreviewText.Text = preview.Text;
            _remPreviewText.Foreground = preview.Valid ? _palette.Jade : _palette.Accent;
        }
        catch (Exception ex)
        {
            if (version == _previewVersion && _remPreviewText is not null)
            {
                _remPreviewText.Text = "预览失败：" + ex.Message;
                _remPreviewText.Foreground = _palette.Accent;
            }
        }
    }

    private async void SubmitAdd()
    {
        if (_addBusy || _app.Snapshot is null)
        {
            return;
        }
        var title = _addTitle.Trim();
        if (string.IsNullOrEmpty(title))
        {
            _addError = _addMode == "flow" ? "先写一下要做什么。" : "先写一下提醒的内容。";
            BuildAddModal();
            return;
        }
        _addBusy = true;
        _addError = null;
        try
        {
            if (_addMode == "flow")
            {
                var flows = _app.Snapshot.Flows;
                if (flows.Count == 0)
                {
                    _addError = "还没有流程，先定义一个流程再新建任务。";
                    BuildAddModal();
                    return;
                }
                var flow = flows.FirstOrDefault(f => f.Id == _addFlowId) ?? flows[0];
                await _app.SendAsync("create_task", new { title, flowId = flow.Id });
            }
            else
            {
                await _app.SendAsync("add_reminder", new
                {
                    title,
                    repeat = _remRepeat,
                    date = _remRepeat == "once" ? _remDate : null,
                    time = $"{_remHour:D2}:{_remMinute:D2}",
                });
            }
            CloseModal();
            _activeTab = "today";
            _pendingResetScroll = false;
            Render();
        }
        catch (Exception ex)
        {
            _addError = ex.Message;
            BuildAddModal();
        }
        finally
        {
            _addBusy = false;
        }
    }

    private void OpenFlowEditor(FlowView? flow)
    {
        var snapshot = _app.Snapshot;
        if (snapshot is null || _fatalMessage is not null)
        {
            return;
        }
        ClearOverlay();
        _modal = "flow";
        _flowId = flow?.Id;
        _flowName = flow?.Name ?? "";
        _flowSteps = flow is not null
            ? flow.Steps.Select(s => new StepDraft { Name = s.Name, Minutes = s.Minutes }).ToList()
            : [new StepDraft { Name = "", Minutes = 1440 }];
        _flowError = null;
        BuildFlowModal();
    }

    private void BuildFlowModal()
    {
        var snapshot = _app.Snapshot;
        if (snapshot is null)
        {
            return;
        }
        var p = _palette;
        var body = Ui.VStack(11);

        var header = new Grid();
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var heading = Ui.VStack(2);
        heading.Children.Add(Ui.Text(_flowId is null ? "新建流程" : "编辑流程", 18, p.Ink, FontWeights.SemiBold));
        heading.Children.Add(Ui.Text("只影响之后新建的任务。", 11, p.Muted));
        header.Children.Add(heading);
        var close = Ui.Btn(p, null, CloseModal, BtnKind.Icon, Symbol.Cancel, width: 30, height: 30, tooltip: "关闭");
        Grid.SetColumn(close, 1);
        close.VerticalAlignment = VerticalAlignment.Top;
        header.Children.Add(close);
        body.Children.Add(header);

        var nameBox = Ui.Input(p, "流程名称，例如：年度续约流程", _flowName);
        nameBox.MaxLength = 30;
        nameBox.TextChanged += (_, _) => _flowName = nameBox.Text;
        body.Children.Add(nameBox);

        var stepsLabel = Ui.Text("步骤（上移 / 下移就是改「下一步」）", 11, p.Muted);
        stepsLabel.Margin = new Thickness(0, 2, 0, 0);
        body.Children.Add(stepsLabel);

        var stepsStack = Ui.VStack(6);
        for (var i = 0; i < _flowSteps.Count; i++)
        {
            var index = i;
            var step = _flowSteps[index];
            var row = new Grid();
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
            row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

            var number = new Border
            {
                Width = 24,
                Height = 24,
                CornerRadius = new CornerRadius(999),
                Background = p.Paper2,
                Margin = new Thickness(0, 0, 8, 0),
                Child = Ui.Text((index + 1).ToString(), 10.5, p.Muted, FontWeights.SemiBold, align: TextAlignment.Center),
            };
            row.Children.Add(number);

            var stepName = Ui.Input(p, "步骤名称", step.Name, 12);
            stepName.MaxLength = 30;
            stepName.TextChanged += (_, _) => step.Name = stepName.Text;
            Grid.SetColumn(stepName, 1);
            row.Children.Add(stepName);

            var durationSource = Durations.ToList();
            if (!durationSource.Any(d => d.Minutes == step.Minutes))
            {
                durationSource.Add((step.Minutes, FormatMinutes(step.Minutes)));
            }
            var durationIndex = Math.Max(0, durationSource.FindIndex(d => d.Minutes == step.Minutes));
            var duration = Ui.Combo(p, durationSource.Select(d => d.Label), durationIndex, 11.5);
            duration.Width = 104;
            duration.Margin = new Thickness(7, 0, 0, 0);
            duration.SelectionChanged += (_, _) =>
            {
                if (duration.SelectedIndex >= 0 && duration.SelectedIndex < durationSource.Count)
                {
                    var minutes = durationSource[duration.SelectedIndex].Minutes;
                    if (minutes != step.Minutes)
                    {
                        step.Minutes = minutes;
                        BuildFlowModal();
                    }
                }
            };
            Grid.SetColumn(duration, 2);
            row.Children.Add(duration);

            var up = Ui.Btn(p, "↑", () => MoveStep(index, -1), BtnKind.Subtle, width: 28, height: 28, tooltip: "上移", fontSize: 13);
            up.Margin = new Thickness(4, 0, 0, 0);
            Grid.SetColumn(up, 3);
            row.Children.Add(up);
            var down = Ui.Btn(p, "↓", () => MoveStep(index, 1), BtnKind.Subtle, width: 28, height: 28, tooltip: "下移", fontSize: 13);
            Grid.SetColumn(down, 4);
            row.Children.Add(down);
            var remove = Ui.Btn(p, null, () => RemoveStep(index), BtnKind.Icon, Symbol.Delete, width: 28, height: 28, tooltip: "删除步骤");
            Grid.SetColumn(remove, 5);
            row.Children.Add(remove);
            stepsStack.Children.Add(row);
        }
        var stepsScroll = new ScrollViewer
        {
            Content = stepsStack,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            MaxHeight = 300,
        };
        body.Children.Add(stepsScroll);

        body.Children.Add(Ui.Btn(p, "添加一步", () =>
        {
            _flowSteps.Add(new StepDraft { Name = "", Minutes = 1440 });
            _flowError = null;
            BuildFlowModal();
        }, BtnKind.Ghost, Symbol.Add, fontSize: 11.5, height: 32));

        if (_flowError is not null)
        {
            body.Children.Add(Ui.Text(_flowError, 11.5, p.AccentDeep, wrap: TextWrapping.Wrap));
        }

        var footer = new Grid();
        footer.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        footer.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        if (_flowId is not null)
        {
            var delete = Ui.Btn(p, "删除流程", () => { _ = DeleteFlowAsync(); }, BtnKind.Danger, fontSize: 11.5);
            delete.HorizontalAlignment = HorizontalAlignment.Left;
            footer.Children.Add(delete);
        }
        var buttons = Ui.HStack(8);
        buttons.HorizontalAlignment = HorizontalAlignment.Right;
        buttons.Children.Add(Ui.Btn(p, "取消", CloseModal, BtnKind.Ghost));
        buttons.Children.Add(Ui.Btn(p, "保存", () => { _ = SaveFlowAsync(); }, BtnKind.Primary));
        Grid.SetColumn(buttons, 1);
        footer.Children.Add(buttons);
        body.Children.Add(footer);

        ShowCenteredModal(body, 680);
    }

    private static string FormatMinutes(uint minutes)
    {
        return minutes switch
        {
            < 60 => $"{minutes} 分钟",
            < 1440 when minutes % 60 == 0 => $"{minutes / 60} 小时",
            1440 => "1 天",
            _ when minutes % 1440 == 0 => $"{minutes / 1440} 天",
            _ => $"{minutes / 60} 小时 {minutes % 60} 分钟",
        };
    }

    private void MoveStep(int index, int delta)
    {
        var target = index + delta;
        if (target < 0 || target >= _flowSteps.Count)
        {
            return;
        }
        (_flowSteps[index], _flowSteps[target]) = (_flowSteps[target], _flowSteps[index]);
        _flowError = null;
        BuildFlowModal();
    }

    private void RemoveStep(int index)
    {
        if (_flowSteps.Count <= 1)
        {
            _flowError = "至少保留一个步骤。";
            BuildFlowModal();
            return;
        }
        _flowSteps.RemoveAt(index);
        _flowError = null;
        BuildFlowModal();
    }

    private async Task SaveFlowAsync()
    {
        try
        {
            await _app.SendAsync("save_flow", new
            {
                id = _flowId,
                name = _flowName,
                steps = _flowSteps.Select(s => new { name = s.Name, minutes = s.Minutes }).ToArray(),
            });
            CloseModal();
            _activeTab = "flows";
            _pendingResetScroll = false;
            Render();
        }
        catch (Exception ex)
        {
            _flowError = ex.Message;
            BuildFlowModal();
        }
    }

    private async Task DeleteFlowAsync()
    {
        if (_flowId is null)
        {
            return;
        }
        try
        {
            await _app.SendAsync("delete_flow", new { id = _flowId });
            CloseModal();
            Render();
        }
        catch (Exception ex)
        {
            _flowError = ex.Message;
            BuildFlowModal();
        }
    }

    private void ShowCenteredModal(UIElement body, double width)
    {
        var p = _palette;
        _modalLayer.Children.Clear();
        var scrim = new Border { Background = p.Scrim };
        scrim.Tapped += (_, _) => CloseModal();
        var card = new Border
        {
            Background = p.Paper,
            BorderBrush = p.Line,
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(16),
            Padding = new Thickness(22, 18, 22, 18),
            Width = width,
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
            Child = body,
        };
        var scroll = new ScrollViewer
        {
            Content = card,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
            MaxHeight = Math.Max(300, (_root.ActualHeight > 0 ? _root.ActualHeight : 700) - 80),
            HorizontalAlignment = HorizontalAlignment.Center,
            VerticalAlignment = VerticalAlignment.Center,
        };
        // 只允许点遮罩关闭；点在卡片内部（包括空白处）不应冒泡到遮罩。
        card.Tapped += (_, e) => e.Handled = true;
        scroll.Tapped += (_, e) => e.Handled = true;
        _modalLayer.Children.Add(scrim);
        _modalLayer.Children.Add(scroll);
        _modalLayer.Visibility = Visibility.Visible;
    }

    private void OpenSettings()
    {
        if (_app.Snapshot is null || _fatalMessage is not null)
        {
            return;
        }
        ClearOverlay();
        _modal = "settings";
        BuildSettingsModal();
    }

    private void BuildSettingsModal()
    {
        var snapshot = _app.Snapshot;
        if (snapshot is null)
        {
            return;
        }
        var p = _palette;
        var settings = snapshot.Settings;

        var content = Ui.VStack(4);
        var head = new Grid { Margin = new Thickness(0, 0, 0, 6) };
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        head.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        head.Children.Add(Ui.Text("设置", 18, p.Ink, FontWeights.SemiBold));
        var close = Ui.Btn(p, null, CloseModal, BtnKind.Icon, Symbol.Cancel, width: 30, height: 30, tooltip: "关闭");
        Grid.SetColumn(close, 1);
        head.Children.Add(close);
        content.Children.Add(head);

        content.Children.Add(SettingToggle("开机自启动", "登录 Windows 后在托盘静默启动。", settings.Autostart, value => ApplySetting("autostart", value)));
        content.Children.Add(SettingToggle("每日晨间简报", "每天第一次打开时汇总今日待办。", settings.MorningBrief, value => ApplySetting("morningBrief", value)));
        content.Children.Add(SettingToggle("系统通知", "提醒与简报到点弹出 Windows 通知。", settings.Notifications, value => ApplySetting("notifications", value)));
        content.Children.Add(SettingToggle("关闭窗口时留在系统托盘", "关闭后计时与提醒继续运行。", settings.CloseToTray, value => ApplySetting("closeToTray", value)));
        content.Children.Add(SettingToggle("在桌面显示今日卡片", "与标题栏图钉、卡片上的按钮同步。", settings.DesktopCard, value => ApplySetting("desktopCard", value)));
        content.Children.Add(SettingToggle("桌面卡片置顶", "关闭后卡片会被普通窗口盖住。", settings.CardTopmost, value => ApplySetting("cardTopmost", value)));

        content.Children.Add(Ui.Divider(p));
        var themeTitle = Ui.Text("配色", 12.5, p.Ink, FontWeights.SemiBold);
        themeTitle.Margin = new Thickness(0, 5, 0, 0);
        content.Children.Add(themeTitle);
        content.Children.Add(Ui.Text($"自动模式随时间切换：清晨 / 白天 / 黄昏 / 夜晚（现在是{settings.PhaseLabel}）。", 10.5, p.Muted, wrap: TextWrapping.Wrap));
        var themes = Ui.Wrap(6, 6);
        foreach (var (key, label) in new[] { ("auto", "自动"), ("dawn", "清晨"), ("day", "白天"), ("dusk", "黄昏"), ("night", "夜晚") })
        {
            themes.Children.Add(Ui.Btn(
                p,
                label,
                () => ApplySetting("theme", key),
                BtnKind.Chip,
                selected: settings.Theme == key,
                fontSize: 11));
        }
        content.Children.Add(themes);

        content.Children.Add(Ui.Divider(p));
        var test = Ui.Btn(p, "发送测试通知", () => { _ = _app.SendSafeAsync("test_notification"); }, BtnKind.Ghost, fontSize: 11.5, height: 32);
        test.HorizontalAlignment = HorizontalAlignment.Left;
        content.Children.Add(test);
        content.Children.Add(Ui.Text("数据目录", 10.5, p.Muted));
        content.Children.Add(Ui.Text(snapshot.DataDir, 10.5, p.Ink2, wrap: TextWrapping.Wrap));
        content.Children.Add(Ui.Text($"Fleeting 流年 v{snapshot.Version}", 10.5, p.Faint));
        if (!string.IsNullOrWhiteSpace(snapshot.DbError))
        {
            content.Children.Add(Ui.Text("数据库提示：" + snapshot.DbError, 10.5, p.AccentDeep, wrap: TextWrapping.Wrap));
        }

        var scroll = new ScrollViewer
        {
            Content = content,
            VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
            Padding = new Thickness(20, 16, 18, 20),
        };
        var drawerGrid = new Grid();
        drawerGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
        drawerGrid.RowDefinitions.Add(new RowDefinition { Height = new GridLength(1, GridUnitType.Star) });
        var headerBorder = new Border
        {
            BorderBrush = p.Line,
            BorderThickness = new Thickness(0, 0, 0, 1),
            Padding = new Thickness(20, 16, 14, 10),
            Child = head,
        };
        // head 已加入 content，移到抽屉顶部会重复；这里抽离并重建一个标题行。
        var drawerHeader = new Grid();
        drawerHeader.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        drawerHeader.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        drawerHeader.Children.Add(Ui.Text("设置", 18, p.Ink, FontWeights.SemiBold));
        var headerClose = Ui.Btn(p, null, CloseModal, BtnKind.Icon, Symbol.Cancel, width: 30, height: 30, tooltip: "关闭");
        Grid.SetColumn(headerClose, 1);
        drawerHeader.Children.Add(headerClose);
        headerBorder.Child = drawerHeader;
        content.Children.Remove(head);

        var drawer = new Border
        {
            Background = p.Paper,
            BorderBrush = p.Line,
            BorderThickness = new Thickness(1, 0, 0, 0),
            Width = 380,
            HorizontalAlignment = HorizontalAlignment.Right,
            VerticalAlignment = VerticalAlignment.Stretch,
        };
        drawer.Tapped += (_, e) => e.Handled = true;
        drawerGrid.Children.Add(headerBorder);
        Grid.SetRow(scroll, 1);
        drawerGrid.Children.Add(scroll);
        drawer.Child = drawerGrid;

        _modalLayer.Children.Clear();
        var scrim = new Border { Background = p.Scrim };
        scrim.Tapped += (_, _) => CloseModal();
        _modalLayer.Children.Add(scrim);
        _modalLayer.Children.Add(drawer);
        _modalLayer.Visibility = Visibility.Visible;
    }

    private Border SettingToggle(string title, string subtitle, bool value, Action<bool> changed)
    {
        var p = _palette;
        var row = new Grid { Padding = new Thickness(0, 7, 0, 7) };
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        row.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        var texts = Ui.VStack(1);
        texts.Children.Add(Ui.Text(title, 12.5, p.Ink, FontWeights.SemiBold));
        texts.Children.Add(Ui.Text(subtitle, 10.5, p.Muted, wrap: TextWrapping.Wrap));
        row.Children.Add(texts);
        var toggle = Ui.Switch(p, value);
        toggle.Toggled += (_, _) =>
        {
            if (toggle.IsOn != value)
            {
                changed(toggle.IsOn);
            }
        };
        Grid.SetColumn(toggle, 1);
        row.Children.Add(toggle);
        return new Border { Child = row };
    }

    private async void ApplySetting(string key, object value)
    {
        var snapshot = _app.Snapshot;
        if (snapshot is null)
        {
            return;
        }
        var s = snapshot.Settings;
        var args = new Dictionary<string, object?>
        {
            ["autostart"] = s.Autostart,
            ["morningBrief"] = s.MorningBrief,
            ["notifications"] = s.Notifications,
            ["closeToTray"] = s.CloseToTray,
            ["desktopCard"] = s.DesktopCard,
            ["cardTopmost"] = s.CardTopmost,
            ["theme"] = s.Theme,
        };
        args[key] = value;
        var result = await _app.SendSafeAsync("apply_settings", args);
        if (result is null)
        {
            result = await _app.SendSafeAsync("get_snapshot");
        }
        if (_modal == "settings" && result is not null)
        {
            BuildSettingsModal();
        }
    }

    // ---------- 提示条 ----------

    private void RenderToast(Snapshot snapshot)
    {
        if (snapshot.Toast is null)
        {
            if (_toastShownId != -2)
            {
                HideToast();
            }
            return;
        }
        var toast = snapshot.Toast;
        if (toast.Id == _toastShownId)
        {
            return;
        }
        ShowToast(toast.Title, toast.Detail, toast.Undoable && snapshot.CanUndo, toast.Kind == "error", toast.Id, toast.RemainingMs > 0 ? toast.RemainingMs : toast.TtlMs);
    }

    private void ShowErrorToast(string message)
    {
        ShowToast("出错了", message, false, true, -2, 6000);
    }

    private void ShowToast(string title, string detail, bool undoable, bool error, long id, long ms)
    {
        var p = _palette;
        _toastLayer.Children.Clear();
        var card = new Border
        {
            Background = p.ToastBg,
            CornerRadius = new CornerRadius(12),
            Padding = new Thickness(14, 10, 12, 11),
            MinWidth = 280,
            MaxWidth = 520,
        };
        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var dot = new Border
        {
            Width = 7,
            Height = 7,
            CornerRadius = new CornerRadius(999),
            Background = error ? p.Accent : p.Jade,
            Margin = new Thickness(0, 0, 10, 0),
            VerticalAlignment = VerticalAlignment.Top,
        };
        grid.Children.Add(dot);
        var texts = Ui.VStack(2);
        texts.Children.Add(Ui.Text(title, 12.5, p.ToastFg, FontWeights.SemiBold, wrap: TextWrapping.Wrap));
        if (!string.IsNullOrWhiteSpace(detail))
        {
            texts.Children.Add(Ui.Text(detail, 11, p.ToastFg, wrap: TextWrapping.Wrap));
        }
        Grid.SetColumn(texts, 1);
        grid.Children.Add(texts);

        if (undoable)
        {
            var undo = new Button
            {
                Content = Ui.Text("撤销", 11.5, p.ToastFg, FontWeights.SemiBold),
                Background = p.Transparent,
                BorderThickness = new Thickness(0),
                Padding = new Thickness(9, 5, 9, 5),
                MinHeight = 0,
                MinWidth = 0,
                VerticalAlignment = VerticalAlignment.Center,
                UseSystemFocusVisuals = false,
            };
            undo.Resources["ButtonBackgroundPointerOver"] = p.ToastFg;
            undo.Resources["ButtonBackgroundPressed"] = p.ToastFg;
            undo.Resources["ButtonForegroundPointerOver"] = p.ToastBg;
            undo.Resources["ButtonForegroundPressed"] = p.ToastBg;
            undo.Click += (_, _) =>
            {
                HideToast();
                _ = _app.SendSafeAsync("undo");
            };
            Grid.SetColumn(undo, 2);
            grid.Children.Add(undo);
        }

        card.Child = grid;
        _toastLayer.Children.Add(card);
        _toastShownId = id;
        _toastShownDetail = detail;
        _toastTimer.Stop();
        _toastTimer.Interval = TimeSpan.FromMilliseconds(Math.Max(1200, ms));
        _toastTimer.Start();
    }

    private void HideToast()
    {
        _toastTimer.Stop();
        _toastLayer.Children.Clear();
        // 保留最近显示过的提示编号：后端在 TTL 到期前仍会随快照带来同一条提示，
        // 否则它会在下一次快照刷新时重新弹出来。
    }

    // ---------- Win32 ----------

    [System.Runtime.InteropServices.DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hwnd);
}
