using System.Collections.Concurrent;
using System.Diagnostics;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Fleeting.Backend;

/// <summary>
/// 与 Rust 后端进程通过 stdio NDJSON 通信。
/// 这里只做协议收发和反序列化，不包含任何业务规则。
/// </summary>
public sealed class BackendClient : IDisposable
{
    private readonly ConcurrentDictionary<string, TaskCompletionSource<JsonElement>> _pending = new();
    private readonly JsonSerializerOptions _json = new(JsonSerializerDefaults.Web)
    {
        DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    };

    private Process? _process;
    private StreamWriter? _stdin;
    private Task? _stdoutTask;
    private Task? _stderrTask;
    private readonly SemaphoreSlim _writeGate = new(1, 1);
    private long _nextId;
    private volatile bool _stopping;
    private int _exitNotified;

    public JsonSerializerOptions JsonOptions => _json;

    public event Action<Snapshot>? SnapshotReceived;
    public event Action? OpenTodayRequested;
    public event Action<string>? FatalError;
    public event Action<string>? StderrLine;
    public event Action? Exited;

    public bool IsRunning => _process is { HasExited: false };

    public static string ResolveBackendPath()
    {
        var configured = Environment.GetEnvironmentVariable("FLEETING_BACKEND_EXE");
        if (!string.IsNullOrWhiteSpace(configured) && File.Exists(configured))
        {
            return configured;
        }
        return Path.Combine(AppContext.BaseDirectory, "fleeting-backend.exe");
    }

    public Task StartAsync()
    {
        var exe = ResolveBackendPath();
        if (!File.Exists(exe))
        {
            throw new BackendException($"找不到 Rust 后端程序：{exe}");
        }

        var psi = new ProcessStartInfo
        {
            FileName = exe,
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            StandardInputEncoding = new UTF8Encoding(false),
            StandardOutputEncoding = new UTF8Encoding(false),
            StandardErrorEncoding = new UTF8Encoding(false),
            WorkingDirectory = Path.GetDirectoryName(exe) ?? AppContext.BaseDirectory,
        };
        // 开机自启要注册 UI 的 exe，而不是后端进程。
        psi.Environment["FLEETING_UI_EXE"] = Environment.ProcessPath ?? "";
        if (Environment.GetCommandLineArgs().Any(a => string.Equals(a, "--seed-demo", StringComparison.OrdinalIgnoreCase)))
        {
            psi.ArgumentList.Add("--seed-demo");
        }

        _process = Process.Start(psi) ?? throw new BackendException("无法启动 Rust 后端进程");
        _stdin = _process.StandardInput;
        _stdin.AutoFlush = true;
        _stdoutTask = Task.Run(ReadStdoutAsync);
        _stderrTask = Task.Run(ReadStderrAsync);
        return Task.CompletedTask;
    }

    private async Task ReadStdoutAsync()
    {
        try
        {
            while (await _process!.StandardOutput.ReadLineAsync() is { } line)
            {
                if (string.IsNullOrWhiteSpace(line))
                {
                    continue;
                }
                try
                {
                    using var doc = JsonDocument.Parse(line);
                    var root = doc.RootElement.Clone();
                    if (root.TryGetProperty("event", out var ev))
                    {
                        DispatchEvent(ev.GetString(), root);
                        continue;
                    }
                    if (root.TryGetProperty("id", out var idEl) &&
                        _pending.TryRemove(idEl.GetString() ?? "", out var tcs))
                    {
                        tcs.TrySetResult(root);
                    }
                }
                catch (JsonException ex)
                {
                    StderrLine?.Invoke($"无法解析后端消息：{ex.Message}");
                }
            }
        }
        catch (Exception ex) when (!_stopping)
        {
            StderrLine?.Invoke($"读取后端输出失败：{ex.Message}");
        }
        finally
        {
            FailPending("后端已退出");
            if (!_stopping && Interlocked.Exchange(ref _exitNotified, 1) == 0)
            {
                Exited?.Invoke();
            }
        }
    }

    private async Task ReadStderrAsync()
    {
        try
        {
            while (await _process!.StandardError.ReadLineAsync() is { } line)
            {
                StderrLine?.Invoke(line);
            }
        }
        catch
        {
            // 进程退出时标准错误流可能被关闭，忽略即可。
        }
    }

    private void DispatchEvent(string? name, JsonElement root)
    {
        switch (name)
        {
            case "snapshot":
                if (root.TryGetProperty("data", out var data))
                {
                    try
                    {
                        var snapshot = data.Deserialize<Snapshot>(_json);
                        if (snapshot is not null)
                        {
                            SnapshotReceived?.Invoke(snapshot);
                        }
                    }
                    catch (JsonException ex)
                    {
                        StderrLine?.Invoke($"无法解析状态快照：{ex.Message}");
                    }
                }
                break;
            case "open-today":
                OpenTodayRequested?.Invoke();
                break;
            case "fatal":
                FatalError?.Invoke(root.TryGetProperty("message", out var msg)
                    ? msg.GetString() ?? "后端发生错误"
                    : "后端发生错误");
                break;
        }
    }

    private void FailPending(string message)
    {
        foreach (var pair in _pending)
        {
            if (_pending.TryRemove(pair.Key, out var tcs))
            {
                tcs.TrySetException(new BackendException(message));
            }
        }
    }

    /// <summary>发送一条命令并等待后端应答；业务失败会抛出 BackendException。</summary>
    public async Task<JsonElement> SendAsync(string command, object? args = null, int timeoutMs = 15000)
    {
        if (_process is null || _stdin is null || _process.HasExited)
        {
            throw new BackendException("后端尚未启动或已经退出");
        }

        var id = Interlocked.Increment(ref _nextId).ToString();
        var payload = JsonSerializer.Serialize(new Dictionary<string, object?>
        {
            ["id"] = id,
            ["cmd"] = command,
            ["args"] = args ?? new Dictionary<string, object?>(),
        }, _json);

        var tcs = new TaskCompletionSource<JsonElement>(TaskCreationOptions.RunContinuationsAsynchronously);
        _pending[id] = tcs;

        try
        {
            await _writeGate.WaitAsync();
            try
            {
                await _stdin.WriteLineAsync(payload);
                await _stdin.FlushAsync();
            }
            finally
            {
                _writeGate.Release();
            }

            JsonElement root;
            try
            {
                root = await tcs.Task.WaitAsync(TimeSpan.FromMilliseconds(timeoutMs));
            }
            catch (TimeoutException)
            {
                _pending.TryRemove(id, out _);
                throw new BackendException("后端响应超时");
            }

            if (!root.TryGetProperty("ok", out var ok) || !ok.GetBoolean())
            {
                var error = root.TryGetProperty("error", out var err)
                    ? err.GetString() ?? "操作失败"
                    : "操作失败";
                throw new BackendException(error);
            }

            return root.TryGetProperty("data", out var data) ? data.Clone() : default;
        }
        finally
        {
            _pending.TryRemove(id, out _);
        }
    }

    public async Task StopAsync()
    {
        if (_stopping)
        {
            return;
        }
        _stopping = true;
        try
        {
            if (_stdin is not null)
            {
                try
                {
                    await _stdin.FlushAsync();
                    _stdin.Close();
                }
                catch
                {
                    // 忽略关闭管道时的异常。
                }
            }
            if (_process is not null)
            {
                try
                {
                    if (!_process.WaitForExit(1500))
                    {
                        _process.Kill(entireProcessTree: true);
                    }
                }
                catch
                {
                    // 进程可能刚好退出。
                }
            }
            if (_stdoutTask is not null)
            {
                await Task.WhenAny(_stdoutTask, Task.Delay(500));
            }
            if (_stderrTask is not null)
            {
                await Task.WhenAny(_stderrTask, Task.Delay(200));
            }
        }
        finally
        {
            _process?.Dispose();
            _process = null;
            _stdin = null;
        }
    }

    public void Dispose()
    {
        try
        {
            _stdin?.Dispose();
        }
        catch
        {
            // ignore
        }
        _process?.Dispose();
        _writeGate.Dispose();
    }
}
