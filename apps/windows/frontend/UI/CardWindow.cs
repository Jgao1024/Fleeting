using System.Runtime.InteropServices;
using Fleeting.Backend;
using Microsoft.UI;
using Microsoft.UI.Windowing;
using Microsoft.UI.Text;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Windows.Foundation;
using Windows.Graphics;
using Windows.UI.Text;
using WinRT.Interop;

namespace Fleeting.UI;

/// <summary>
/// 桌面上的“今日卡片”窗口。只展示快照和转发点击命令，不包含业务逻辑。
/// </summary>
public sealed class CardWindow
{
    private const int WindowWidth = 336;
    private const double WindowMaxHeight = 620;

    private readonly Window _window;
    private readonly FleetingApp _app;
    private readonly Palette _palette;
    private readonly Action _openMain;
    private readonly Border _root;
    private readonly StackPanel _body;
    private readonly IntPtr _hwnd;
    private readonly DispatcherTimer _saveTimer;
    private bool _positionInitialized;
    private bool _suppressPosition;
    private bool _allowClose;
    private bool _isShown;
    private int _savedX;
    private int _savedY;
    private int _savedHeight;

    public CardWindow(FleetingApp app, Palette palette, Action openMain)
    {
        _app = app;
        _palette = palette;
        _openMain = openMain;

        _body = Ui.VStack(10, new Thickness(16, 14, 16, 14));
        _root = new Border
        {
            Background = palette.Paper,
            BorderBrush = palette.Line,
            BorderThickness = new Thickness(1),
            Child = _body,
            Width = WindowWidth,
        };

        _window = new Window { Title = "流年 · 今日卡片", Content = _root };
        _window.AppWindow.Title = "流年 · 今日卡片";
        _hwnd = Win32Interop.GetWindowFromWindowId(_window.AppWindow.Id);
        ConfigureWindow();

        _saveTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(500) };
        _saveTimer.Tick += (_, _) =>
        {
            _saveTimer.Stop();
            if (!_suppressPosition)
            {
                _ = _app.SendQuietAsync("save_card_pos", new { x = _savedX, y = _savedY });
            }
        };

        _window.AppWindow.Changed += (_, args) =>
        {
            if (args.DidPositionChange && !_suppressPosition && _positionInitialized)
            {
                var pos = _window.AppWindow.Position;
                _savedX = pos.X;
                _savedY = pos.Y;
                _saveTimer.Stop();
                _saveTimer.Start();
            }
        };

        _window.AppWindow.Closing += (_, args) =>
        {
            if (!_allowClose)
            {
                args.Cancel = true;
                Hide();
            }
        };

        _root.DoubleTapped += (_, e) =>
        {
            e.Handled = true;
            _openMain();
        };
    }

    private void ConfigureWindow()
    {
        var presenter = _window.AppWindow.Presenter as OverlappedPresenter;
        if (presenter is not null)
        {
            presenter.SetBorderAndTitleBar(false, false);
            presenter.IsResizable = false;
            presenter.IsMaximizable = false;
            presenter.IsMinimizable = false;
            presenter.IsAlwaysOnTop = true;
        }

        var style = GetWindowLongPtrW(_hwnd, -20);
        style = new IntPtr((style.ToInt64() | 0x00000080L) & ~0x00040000L); // WS_EX_TOOLWINDOW，去掉 WS_EX_APPWINDOW
        SetWindowLongPtrW(_hwnd, -20, style);
        SetWindowPos(_hwnd, IntPtr.Zero, 0, 0, 0, 0, 0x27);

        // Windows 11 上让无边框卡片跟随系统圆角。
        var round = 2;
        try
        {
            DwmSetWindowAttribute(_hwnd, 33, ref round, sizeof(int));
        }
        catch
        {
            // Windows 10 没有该属性，忽略。
        }
    }

    public void Update(Snapshot snapshot, bool show)
    {
        _palette.Apply(snapshot.Phase);
        _root.Background = _palette.Paper;
        _root.BorderBrush = _palette.Line;

        var presenter = _window.AppWindow.Presenter as OverlappedPresenter;
        if (presenter is not null)
        {
            presenter.IsAlwaysOnTop = snapshot.Settings.CardTopmost || snapshot.CardTopmost;
        }

        if (!show || !snapshot.Settings.DesktopCard)
        {
            Hide();
            return;
        }

        Rebuild(snapshot);
        EnsurePosition(snapshot);

        _root.UpdateLayout();
        var height = (int)Math.Min(WindowMaxHeight, Math.Ceiling(_root.DesiredSize.Height));
        if (height < 80)
        {
            height = 80;
        }
        if (height != _savedHeight || !_isShown)
        {
            _savedHeight = height;
            ResizeAndMove(_savedX, _savedY, height);
        }
        ShowNoActivate();
    }

    private void Rebuild(Snapshot snapshot)
    {
        _body.Children.Clear();
        var today = snapshot.Today;
        var p = _palette;

        // 顶部：品牌 + 日期 + 关闭按钮。
        var header = new Grid();
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        header.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var brand = new Border
        {
            Width = 24,
            Height = 24,
            CornerRadius = new CornerRadius(7),
            Background = p.Jade,
            Child = Ui.Text("流", 13, p.OnAccent, FontWeights.Bold, align: TextAlignment.Center),
            HorizontalAlignment = HorizontalAlignment.Left,
            VerticalAlignment = VerticalAlignment.Center,
        };
        var titleRow = Ui.HStack(8);
        titleRow.Children.Add(brand);
        titleRow.Children.Add(Ui.Text("今天", 17, p.Ink, FontWeights.SemiBold));
        titleRow.Children.Add(Ui.Text(today.DateLabel, 11, p.Muted));

        var close = Ui.Btn(p, null, () => _ = _app.SendSafeAsync("toggle_desktop_card"), BtnKind.Icon, Symbol.Cancel, height: 28, width: 28, tooltip: "隐藏桌面卡片");
        Grid.SetColumn(close, 1);
        header.Children.Add(titleRow);
        header.Children.Add(close);

        var dragArea = new Border
        {
            Background = p.Transparent,
            Child = header,
        };
        dragArea.PointerPressed += (_, e) =>
        {
            if (e.GetCurrentPoint(null).Properties.IsLeftButtonPressed)
            {
                StartDrag();
            }
        };

        var summary = new Grid { Margin = new Thickness(0, 1, 0, 0) };
        summary.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        summary.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        summary.Children.Add(Ui.Text(today.Summary, 10.5, p.Muted, trim: true));
        var sortHint = Ui.Text("按优先级排", 10.5, p.Accent, FontWeights.SemiBold);
        sortHint.HorizontalAlignment = HorizontalAlignment.Right;
        Grid.SetColumn(sortHint, 1);
        summary.Children.Add(sortHint);

        _body.Children.Add(dragArea);
        _body.Children.Add(summary);
        _body.Children.Add(Ui.Divider(p));

        if (today.Tasks.Count == 0)
        {
            var empty = Ui.Card(p, new Thickness(14, 18, 14, 18));
            empty.Background = p.Paper2;
            var emptyStack = Ui.VStack(6);
            var emptyTitle = Ui.Text("今天没有要推进的任务", 13, p.Ink, FontWeights.SemiBold, TextWrapping.Wrap);
            emptyTitle.HorizontalAlignment = HorizontalAlignment.Center;
            var emptyHint = Ui.Text("点这里打开主窗口，新建任务或提醒", 11, p.Muted, wrap: TextWrapping.Wrap, align: TextAlignment.Center);
            emptyHint.HorizontalAlignment = HorizontalAlignment.Center;
            emptyStack.Children.Add(emptyTitle);
            emptyStack.Children.Add(emptyHint);
            empty.Child = emptyStack;
            _body.Children.Add(empty);
        }
        else
        {
            var max = Math.Min(3, today.Tasks.Count);
            for (var i = 0; i < max; i++)
            {
                _body.Children.Add(BuildTaskCard(today.Tasks[i], i == 0));
            }
            if (today.Tasks.Count > max)
            {
                _body.Children.Add(Ui.Text($"还有 {today.Tasks.Count - max} 件要推进，打开主窗口查看全部", 10.5, p.Muted, align: TextAlignment.Center));
            }
        }

        _body.Children.Add(Ui.Text("点圆圈完成当前步骤 · 双击卡片打开主窗口", 10, p.Faint, align: TextAlignment.Center));
    }

    private UIElement BuildTaskCard(TaskView task, bool big)
    {
        var p = _palette;
        var card = Ui.Card(p, new Thickness(12, 10, 12, 10), 12);
        card.Background = p.Card;
        card.Margin = new Thickness(0, big ? 2 : 0, 0, 0);

        var grid = new Grid();
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        var done = Ui.Btn(p, null, () => Advance(task), BtnKind.Icon, big ? Symbol.Accept : null, height: big ? 38 : 24, width: big ? 38 : 24, tooltip: "完成当前步骤");
        done.BorderBrush = big ? p.Accent : p.LineStrong;
        done.BorderThickness = new Thickness(big ? 1.5 : 1);
        done.Background = big ? p.Card : p.Transparent;
        done.CornerRadius = new CornerRadius(999);
        done.Margin = new Thickness(0, 2, 10, 0);
        done.VerticalAlignment = VerticalAlignment.Top;
        if (!big)
        {
            done.Content = new Border
            {
                Width = 10,
                Height = 10,
                CornerRadius = new CornerRadius(999),
                Background = p.Transparent,
                BorderBrush = p.LineStrong,
                BorderThickness = new Thickness(1),
            };
            done.Padding = new Thickness(0);
        }
        Grid.SetColumn(done, 0);

        var center = Ui.VStack(4);
        var meta = Ui.HStack(7);
        meta.Children.Add(Ui.Pill(p, $"P{task.Priority}", big ? p.Accent : p.Paper2, big ? p.OnAccent : p.Muted, 9));
        var flow = Ui.Text(task.FlowName, 10.5, p.Muted, trim: true, maxWidth: big ? 148 : 128);
        meta.Children.Add(flow);
        meta.Children.Add(Ui.Pill(p, $"第 {task.StepNo}/{task.StepTotal} 步", p.Paper2, p.Muted, 9));

        var title = Ui.Text(task.Title, big ? 18 : 13.5, p.Ink, FontWeights.SemiBold, TextWrapping.Wrap);
        center.Children.Add(meta);
        center.Children.Add(title);

        if (task.Next is not null)
        {
            var nextRow = Ui.HStack(6);
            nextRow.Children.Add(Ui.Text("下一步", 10.5, p.Muted));
            nextRow.Children.Add(Ui.Pill(p, task.Next.Name, p.JadeSoft, p.Jade, 10));
            nextRow.Children.Add(Ui.Pill(p, $"给 {task.Next.DurationLabel}", p.JadeSoft, p.Jade, 10));
            center.Children.Add(nextRow);
        }
        Grid.SetColumn(center, 1);

        var right = Ui.VStack(3);
        right.HorizontalAlignment = HorizontalAlignment.Right;
        right.VerticalAlignment = VerticalAlignment.Top;
        var pillBg = task.Overdue ? p.AccentSoft : p.AmberSoft;
        var pillFg = task.Overdue ? p.AccentDeep : p.Amber;
        var dueText = task.Overdue ? task.OverdueShort : task.DueLabel;
        right.Children.Add(Ui.Pill(p, dueText, pillBg, pillFg, 9.5));
        if (!string.IsNullOrWhiteSpace(task.Remaining))
        {
            var hint = Ui.Text(task.Overdue ? task.DueLabel : task.Remaining, 9.5, task.Overdue ? p.AccentDeep : p.Muted);
            hint.HorizontalAlignment = HorizontalAlignment.Right;
            right.Children.Add(hint);
        }
        Grid.SetColumn(right, 2);

        grid.Children.Add(done);
        grid.Children.Add(center);
        grid.Children.Add(right);
        card.Child = grid;

        if (task.Pulse)
        {
            card.BorderBrush = p.Accent;
        }
        return card;
    }

    private async void Advance(TaskView task)
    {
        _ = task;
        await _app.SendSafeAsync("advance_task", new { id = task.Id });
    }

    private void EnsurePosition(Snapshot snapshot)
    {
        if (_positionInitialized)
        {
            return;
        }
        _positionInitialized = true;
        _suppressPosition = true;
        try
        {
            var area = DisplayArea.GetFromWindowId(_window.AppWindow.Id, DisplayAreaFallback.Primary).WorkArea;
            int x;
            int y;
            if (snapshot.Settings.CardPos is { } saved && saved.X > -100000 && saved.Y > -100000)
            {
                x = (int)saved.X;
                y = (int)saved.Y;
            }
            else
            {
                x = area.X + 26;
                y = area.Y + 18;
            }
            var widthPx = (int)Math.Round(WindowWidth * DpiScale());
            x = Math.Clamp(x, area.X - widthPx + 80, area.X + area.Width - 80);
            y = Math.Clamp(y, area.Y, area.Y + area.Height - 80);
            _savedX = x;
            _savedY = y;
            _savedHeight = 260;
            ResizeAndMove(x, y, _savedHeight);
        }
        finally
        {
            _suppressPosition = false;
        }
    }

    private void ResizeAndMove(int x, int y, int height)
    {
        // AppWindow 使用物理像素，XAML 使用 DIP；高分屏下必须按 DPI 换算。
        var scale = DpiScale();
        var widthPx = (int)Math.Round(WindowWidth * scale);
        var heightPx = (int)Math.Round(height * scale);
        _suppressPosition = true;
        try
        {
            _window.AppWindow.MoveAndResize(new RectInt32(x, y, widthPx, heightPx));
        }
        finally
        {
            _suppressPosition = false;
        }
    }

    private double DpiScale()
    {
        var dpi = GetDpiForWindow(_hwnd);
        return dpi > 0 ? dpi / 96.0 : 1.0;
    }

    private void ShowNoActivate()
    {
        if (_isShown)
        {
            return;
        }
        _isShown = true;
        ShowWindow(_hwnd, 4); // SW_SHOWNOACTIVATE
    }

    public void Hide()
    {
        if (!_isShown)
        {
            return;
        }
        _isShown = false;
        ShowWindow(_hwnd, 0);
    }

    private void StartDrag()
    {
        ReleaseCapture();
        SendMessageW(_hwnd, 0xA1, new IntPtr(2), IntPtr.Zero); // WM_NCLBUTTONDOWN / HTCAPTION
    }

    public void Close()
    {
        _allowClose = true;
        _saveTimer.Stop();
        _window.Close();
    }

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    private static extern bool ReleaseCapture();

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern IntPtr SendMessageW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);

    [DllImport("user32.dll", EntryPoint = "GetWindowLongPtrW")]
    private static extern IntPtr GetWindowLongPtrW(IntPtr hWnd, int nIndex);

    [DllImport("user32.dll", EntryPoint = "SetWindowLongPtrW")]
    private static extern IntPtr SetWindowLongPtrW(IntPtr hWnd, int nIndex, IntPtr dwNewLong);

    [DllImport("user32.dll")]
    private static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int x, int y, int cx, int cy, uint flags);

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr hWnd);

    [DllImport("dwmapi.dll")]
    private static extern int DwmSetWindowAttribute(IntPtr hwnd, int attribute, ref int value, int size);
}
