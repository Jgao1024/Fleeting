using Fleeting.Backend;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Markup;
using Microsoft.UI.Xaml.XamlTypeInfo;

namespace Fleeting;

public sealed class App : Application, IXamlMetadataProvider
{
    private Window? _window;
    private FleetingApp? _app;
    private DispatcherQueue? _dispatcher;
    private Mutex? _instanceMutex;
    private EventWaitHandle? _activateEvent;
    private XamlControlsXamlMetaDataProvider? _metadataProvider;

    private const string MutexName = "Local\\Fleeting.SingleInstance";
    private const string EventName = "Local\\Fleeting.ShowWindow";

    public App()
    {
        UnhandledException += OnUnhandledException;
    }

    private XamlControlsXamlMetaDataProvider MetadataProvider
    {
        get
        {
            if (_metadataProvider is null)
            {
                // 没有 App.xaml 时，WinUI 需要这个内置的 XAML 元数据提供器，
                // 否则 XamlControlsResources 初始化会以 E_UNEXPECTED 失败。
                XamlControlsXamlMetaDataProvider.Initialize();
                _metadataProvider = new XamlControlsXamlMetaDataProvider();
            }
            return _metadataProvider;
        }
    }

    public IXamlType GetXamlType(string fullName) => MetadataProvider.GetXamlType(fullName);

    public IXamlType GetXamlType(Type type) => MetadataProvider.GetXamlType(type);

    public XmlnsDefinition[] GetXmlnsDefinitions() => MetadataProvider.GetXmlnsDefinitions();

    private void OnUnhandledException(object sender, Microsoft.UI.Xaml.UnhandledExceptionEventArgs e)
    {
        StartupDiagnostics.Write("界面未处理异常", e.Exception);
        if (_window is MainWindow window)
        {
            e.Handled = true;
            window.ShowFatal(e.Message);
        }
        else
        {
            // 窗口还没建立时让异常继续抛出，保留崩溃现场。
            e.Handled = false;
        }
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        try
        {
            _ = MetadataProvider;
            // 资源必须在 OnLaunched 里合并；在构造函数里设置 Resources 会抛异常。
            Resources.MergedDictionaries.Add(new XamlControlsResources());
            LaunchCore(args);
        }
        catch (Exception ex)
        {
            StartupDiagnostics.Write("初始化界面资源或 OnLaunched 失败", ex);
            throw;
        }
    }

    private void LaunchCore(LaunchActivatedEventArgs args)
    {
        var isFirstInstance = false;
        _instanceMutex = new Mutex(true, MutexName, out isFirstInstance);
        if (!isFirstInstance)
        {
            // 已有实例在跑：唤醒它，避免出现两个托盘图标和两个后端进程。
            try
            {
                using var existing = EventWaitHandle.OpenExisting(EventName);
                existing.Set();
            }
            catch
            {
                // 旧实例刚好退出时事件可能已经消失。
            }
            _instanceMutex.Dispose();
            Environment.Exit(0);
            return;
        }

        _activateEvent = new EventWaitHandle(false, EventResetMode.AutoReset, EventName);
        _dispatcher = DispatcherQueue.GetForCurrentThread();
        ThreadPool.RegisterWaitForSingleObject(
            _activateEvent,
            (_, _) => _dispatcher?.TryEnqueue(() => (_window as MainWindow)?.BringToFront()),
            null,
            Timeout.Infinite,
            executeOnlyOnce: false);

        var commandLine = Environment.GetCommandLineArgs();
        var startHidden = commandLine.Any(a => string.Equals(a, "--autostart", StringComparison.OrdinalIgnoreCase));

        _app = new FleetingApp(_dispatcher ?? DispatcherQueue.GetForCurrentThread());
        var window = new MainWindow(_app, startHidden);
        _window = window;
        window.Closed += (_, _) => _window = null;
        _app.AttachMainWindow(window);

        if (!startHidden)
        {
            window.Activate();
        }
        _ = window.InitializeAsync();
    }
}
