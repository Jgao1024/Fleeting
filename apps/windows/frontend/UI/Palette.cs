using Microsoft.UI.Xaml.Media;
using Windows.UI;

namespace Fleeting.UI;

/// <summary>
/// 四套配色（清晨 / 白天 / 黄昏 / 夜晚）。所有界面元素只引用这里的画刷对象，
/// 阶段变化时直接改颜色即可整体换肤，不重建控件。
/// </summary>
public sealed class Palette
{
    public SolidColorBrush Paper { get; } = Brush();
    public SolidColorBrush Paper2 { get; } = Brush();
    public SolidColorBrush Card { get; } = Brush();
    public SolidColorBrush Ink { get; } = Brush();
    public SolidColorBrush Ink2 { get; } = Brush();
    public SolidColorBrush Muted { get; } = Brush();
    public SolidColorBrush Faint { get; } = Brush();
    public SolidColorBrush Line { get; } = Brush();
    public SolidColorBrush LineStrong { get; } = Brush();
    public SolidColorBrush Accent { get; } = Brush();
    public SolidColorBrush AccentDeep { get; } = Brush();
    public SolidColorBrush AccentSoft { get; } = Brush();
    public SolidColorBrush Jade { get; } = Brush();
    public SolidColorBrush JadeSoft { get; } = Brush();
    public SolidColorBrush Amber { get; } = Brush();
    public SolidColorBrush AmberSoft { get; } = Brush();
    public SolidColorBrush OnAccent { get; } = Brush();
    public SolidColorBrush ToastBg { get; } = Brush();
    public SolidColorBrush ToastFg { get; } = Brush();
    public SolidColorBrush Scrim { get; } = Brush();
    public SolidColorBrush Transparent { get; } = Brush(0x00000000);

    public string PhaseKey { get; private set; } = "day";

    public Palette()
    {
        Apply("day");
    }

    private static SolidColorBrush Brush(uint argb = 0x00000000)
    {
        return new SolidColorBrush(ToColor(argb));
    }

    private static Color ToColor(uint argb)
    {
        return Color.FromArgb(
            (byte)(argb >> 24),
            (byte)(argb >> 16),
            (byte)(argb >> 8),
            (byte)argb);
    }

    private static void Set(SolidColorBrush brush, uint argb)
    {
        brush.Color = ToColor(argb);
    }

    public void Apply(string phase)
    {
        var key = phase switch
        {
            "dawn" => "dawn",
            "dusk" => "dusk",
            "night" => "night",
            _ => "day",
        };
        PhaseKey = key;

        switch (key)
        {
            case "dawn":
                Set(Paper, 0xFFEEF3EE);
                Set(Paper2, 0xFFF5F9F5);
                Set(Card, 0xFFFCFFFB);
                Set(Ink, 0xFF1D2C2E);
                Set(Ink2, 0xFF35484A);
                Set(Muted, 0xFF71807B);
                Set(Faint, 0xFFA2AFA8);
                Set(Line, 0xFFD9E3DB);
                Set(LineStrong, 0xFFC3D1C7);
                Set(Accent, 0xFFEF6F4A);
                Set(AccentDeep, 0xFFBF4C2B);
                Set(AccentSoft, 0xFFFCE9E0);
                Set(Jade, 0xFF2F7A6B);
                Set(JadeSoft, 0xFFDCEEE7);
                Set(Amber, 0xFF9C6616);
                Set(AmberSoft, 0xFFF7EBD3);
                Set(OnAccent, 0xFFFFFFFF);
                Set(ToastBg, 0xFF1D2C2E);
                Set(ToastFg, 0xFFEEF3EE);
                Set(Scrim, 0x731D2C2E);
                break;
            case "dusk":
                Set(Paper, 0xFFF6E8DD);
                Set(Paper2, 0xFFFAEFE6);
                Set(Card, 0xFFFFF8F2);
                Set(Ink, 0xFF332522);
                Set(Ink2, 0xFF4D3A35);
                Set(Muted, 0xFF8A7369);
                Set(Faint, 0xFFB8A397);
                Set(Line, 0xFFEAD3C3);
                Set(LineStrong, 0xFFDBBDA8);
                Set(Accent, 0xFFD8452A);
                Set(AccentDeep, 0xFFA8321C);
                Set(AccentSoft, 0xFFFBDFD3);
                Set(Jade, 0xFF3B6A5C);
                Set(JadeSoft, 0xFFE3EADD);
                Set(Amber, 0xFFA85A10);
                Set(AmberSoft, 0xFFF8E3C6);
                Set(OnAccent, 0xFFFFFFFF);
                Set(ToastBg, 0xFF332522);
                Set(ToastFg, 0xFFF6E8DD);
                Set(Scrim, 0x73332522);
                break;
            case "night":
                Set(Paper, 0xFF141B1A);
                Set(Paper2, 0xFF1A2322);
                Set(Card, 0xFF212C2A);
                Set(Ink, 0xFFEEE7DB);
                Set(Ink2, 0xFFD0C9BC);
                Set(Muted, 0xFF989B92);
                Set(Faint, 0xFF6C726D);
                Set(Line, 0xFF2E3A38);
                Set(LineStrong, 0xFF3D4B48);
                Set(Accent, 0xFFF06A3E);
                Set(AccentDeep, 0xFFFF8A5F);
                Set(AccentSoft, 0xFF3B2821);
                Set(Jade, 0xFF62B89F);
                Set(JadeSoft, 0xFF1E3A33);
                Set(Amber, 0xFFE3A54F);
                Set(AmberSoft, 0xFF3A2E18);
                Set(OnAccent, 0xFFFFFFFF);
                Set(ToastBg, 0xFFEEE7DB);
                Set(ToastFg, 0xFF141B1A);
                Set(Scrim, 0x99000000);
                break;
            default:
                Set(Paper, 0xFFF7F3EC);
                Set(Paper2, 0xFFFBF8F3);
                Set(Card, 0xFFFFFDF9);
                Set(Ink, 0xFF1F2A28);
                Set(Ink2, 0xFF37433F);
                Set(Muted, 0xFF7B7A70);
                Set(Faint, 0xFFA7A296);
                Set(Line, 0xFFE7DFD2);
                Set(LineStrong, 0xFFD8CEBD);
                Set(Accent, 0xFFE6582F);
                Set(AccentDeep, 0xFFB94320);
                Set(AccentSoft, 0xFFFBE9E1);
                Set(Jade, 0xFF2F6C5D);
                Set(JadeSoft, 0xFFE4EFE9);
                Set(Amber, 0xFFA66A14);
                Set(AmberSoft, 0xFFF8ECD8);
                Set(OnAccent, 0xFFFFFFFF);
                Set(ToastBg, 0xFF1F2A28);
                Set(ToastFg, 0xFFF7F3EC);
                Set(Scrim, 0x731F2A28);
                break;
        }
    }
}
