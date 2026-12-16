using System.Diagnostics;
using System.Text.Json;
using Microsoft.UI.Dispatching;

namespace Fleeting.Backend;

/// <summary>
/// UI 与应用状态的唯一接口：负责启动/停止后端进程、缓存最新快照并派发命令。
/// 所有业务都留在 Rust，这里只做转发与状态缓存。
/// </summary>
public sealed class FleetingApp
{
    private readonly BackendClient _client = new();
    private readonly DispatcherQueue _dispatcher;
    private readonly Queue<string> _stderrTail = new();
    private readonly object _stderrGate = new();
    private bool _starting;

    public Snapshot? Snapshot { get; private set; }
    public JsonSerializerOptions JsonOptions => _client.JsonOptions;
    public bool IsExiting { get; set; }
    public MainWindow? MainWindow { get; private set; }

    public event Action<Snapshot>? SnapshotChanged;
    public event Action<string>? ErrorOccurred;
    public event Action? OpenTodayRequested;
    public event Action? BackendExited;

    public FleetingApp(DispatcherQueue dispatcher)
    {
        _dispatcher = dispatcher;
        _client.SnapshotReceived += OnSnapshotReceived;
        _client.OpenTodayRequested += () => _dispatcher.TryEnqueue(() => OpenTodayRequested?.Invoke());
        _client.FatalError += ReportError;
        _client.StderrLine += OnStderrLine;
        _client.Exited += () =>
        {
            if (!IsExiting)
            {
                _dispatcher.TryEnqueue(() => BackendExited?.Invoke());
            }
        };
    }

    public void AttachMainWindow(MainWindow window)
    {
        MainWindow = window;
    }

    private void OnStderrLine(string line)
    {
        Debug.WriteLine($"[backend] {line}");
        lock (_stderrGate)
        {
            _stderrTail.Enqueue(line);
            while (_stderrTail.Count > 20)
            {
                _stderrTail.Dequeue();
            }
        }
    }

    public string StderrTail
    {
        get
        {
            lock (_stderrGate)
            {
                return string.Join(Environment.NewLine, _stderrTail);
            }
        }
    }

    private void OnSnapshotReceived(Snapshot snapshot)
    {
        _dispatcher.TryEnqueue(() => Apply(snapshot));
    }

    private void Apply(Snapshot snapshot)
    {
        Snapshot = snapshot;
        SnapshotChanged?.Invoke(snapshot);
    }

    private void ReportError(string message)
    {
        if (_dispatcher.HasThreadAccess)
        {
            ErrorOccurred?.Invoke(message);
        }
        else
        {
            _dispatcher.TryEnqueue(() => ErrorOccurred?.Invoke(message));
        }
    }

    public void RaiseOpenToday()
    {
        _dispatcher.TryEnqueue(() => OpenTodayRequested?.Invoke());
    }

    /// <summary>启动后端进程并拉取首份快照；失败时通过 ErrorOccurred 上报。</summary>
    public async Task<bool> StartAsync()
    {
        if (_starting)
        {
            return false;
        }
        _starting = true;
        try
        {
            await _client.StartAsync();
            await SendAsync("get_snapshot");
            return true;
        }
        catch (Exception ex)
        {
            ReportError($"无法启动 Rust 后端：{ex.Message}");
            return false;
        }
        finally
        {
            _starting = false;
        }
    }

    /// <summary>发送命令并把应答里的快照写回界面；业务错误通过 BackendException 抛给调用方。</summary>
    public async Task<Snapshot?> SendAsync(string command, object? args = null)
    {
        var data = await _client.SendAsync(command, args);
        if (data.ValueKind == JsonValueKind.Object)
        {
            var snapshot = data.Deserialize<Snapshot>(_client.JsonOptions);
            if (snapshot is not null)
            {
                Apply(snapshot);
                return snapshot;
            }
        }
        return Snapshot;
    }

    /// <summary>发送命令，业务错误交给 ErrorOccurred 统一提示，返回 null 表示失败。</summary>
    public async Task<Snapshot?> SendSafeAsync(string command, object? args = null)
    {
        try
        {
            return await SendAsync(command, args);
        }
        catch (Exception ex)
        {
            ReportError(ex.Message);
            return null;
        }
    }

    /// <summary>不把返回数据当作快照解析的命令（例如提醒预览）。</summary>
    public async Task<JsonElement> SendRawAsync(string command, object? args = null)
    {
        return await _client.SendAsync(command, args);
    }

    /// <summary>不经过业务错误弹窗的调用，适合窗口位置等静默保存。</summary>
    public async Task SendQuietAsync(string command, object? args = null)
    {
        try
        {
            await _client.SendAsync(command, args);
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"[quiet command] {command}: {ex.Message}");
        }
    }

    public async Task ShutdownAsync()
    {
        if (IsExiting)
        {
            return;
        }
        IsExiting = true;
        await _client.StopAsync();
        _client.Dispose();
        Environment.Exit(0);
    }
}
