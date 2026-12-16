using System.Text;

namespace Fleeting;

/// <summary>
/// 启动阶段的错误在界面尚未建立时无法显示，写到数据目录供排查。
/// </summary>
internal static class StartupDiagnostics
{
    private static readonly object Gate = new();

    public static string LogPath =>
        Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
            "Fleeting",
            "startup-error.log");

    public static void Write(string context, Exception? exception = null)
    {
        try
        {
            var sb = new StringBuilder();
            sb.Append('[').Append(DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss")).Append("] ")
                .Append(context).AppendLine();
            if (exception is not null)
            {
                sb.AppendLine(exception.ToString());
            }
            lock (Gate)
            {
                Directory.CreateDirectory(Path.GetDirectoryName(LogPath)!);
                File.AppendAllText(LogPath, sb.ToString());
            }
        }
        catch
        {
            // 诊断日志失败不能影响主流程。
        }
    }
}
