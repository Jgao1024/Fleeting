using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using System.Threading;

namespace Fleeting;

public static class Program
{
    [STAThread]
    private static void Main(string[] args)
    {
        try
        {
            WinRT.ComWrappersSupport.InitializeComWrappers();
            Application.Start(p =>
            {
                var context = new DispatcherQueueSynchronizationContext(DispatcherQueue.GetForCurrentThread());
                SynchronizationContext.SetSynchronizationContext(context);
                try
                {
                    _ = new App();
                }
                catch (Exception ex)
                {
                    StartupDiagnostics.Write("创建 App 失败", ex);
                    throw;
                }
            });
        }
        catch (Exception ex)
        {
            StartupDiagnostics.Write("启动失败", ex);
            throw;
        }
    }
}
