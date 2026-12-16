using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Text;
using Windows.Foundation;
using Windows.UI.Text;

namespace Fleeting.UI;

public enum BtnKind
{
    Primary,
    Ghost,
    Subtle,
    Icon,
    Chip,
    Nav,
    AddBar,
    Danger,
}

/// <summary>纯 C# 界面构建的小工具集：让各页面只描述结构和行为，不重复写样式。</summary>
public static class Ui
{
    public static readonly FontFamily BodyFont = new("Microsoft YaHei UI");

    public static TextBlock Text(
        string text,
        double size,
        Brush fg,
        FontWeight? weight = null,
        TextWrapping wrap = TextWrapping.NoWrap,
        TextAlignment align = TextAlignment.Left,
        double? maxWidth = null,
        bool trim = false)
    {
        var block = new TextBlock
        {
            Text = text,
            FontSize = size,
            Foreground = fg,
            FontFamily = BodyFont,
            TextWrapping = wrap,
            TextAlignment = align,
            VerticalAlignment = VerticalAlignment.Center,
        };
        if (weight is not null)
        {
            block.FontWeight = weight.Value;
        }
        if (maxWidth is not null)
        {
            block.MaxWidth = maxWidth.Value;
        }
        if (trim)
        {
            block.TextTrimming = TextTrimming.CharacterEllipsis;
            block.MaxLines = 1;
        }
        return block;
    }

    public static StackPanel VStack(double spacing = 0, Thickness? margin = null)
    {
        return new StackPanel
        {
            Orientation = Orientation.Vertical,
            Spacing = spacing,
            Margin = margin ?? new Thickness(0),
        };
    }

    public static StackPanel HStack(double spacing = 0, Thickness? margin = null)
    {
        return new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = spacing,
            Margin = margin ?? new Thickness(0),
            VerticalAlignment = VerticalAlignment.Center,
        };
    }

    public static WrapPanel Wrap(double hSpacing = 8, double vSpacing = 8)
    {
        return new WrapPanel { HorizontalSpacing = hSpacing, VerticalSpacing = vSpacing };
    }

    public static Border Card(Palette p, Thickness? padding = null, double radius = 14, Brush? background = null)
    {
        return new Border
        {
            Background = background ?? p.Card,
            BorderBrush = p.Line,
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(radius),
            Padding = padding ?? new Thickness(14, 12, 14, 12),
        };
    }

    public static Border Pill(Palette p, string text, Brush background, Brush foreground, double fontSize = 10.5)
    {
        return new Border
        {
            Background = background,
            CornerRadius = new CornerRadius(999),
            Padding = new Thickness(8, 2, 8, 3),
            VerticalAlignment = VerticalAlignment.Center,
            Child = Text(text, fontSize, foreground, FontWeights.SemiBold),
        };
    }

    public static Border Divider(Palette p)
    {
        return new Border
        {
            Height = 1,
            Background = p.Line,
            Margin = new Thickness(0, 2, 0, 2),
        };
    }

    public static SymbolIcon Icon(Symbol symbol, Brush fg, double size = 16)
    {
        return new SymbolIcon(symbol)
        {
            Foreground = fg,
            Width = size + 4,
            Height = size + 4,
        };
    }

    public static Button Btn(
        Palette p,
        string? text,
        Action? onClick = null,
        BtnKind kind = BtnKind.Ghost,
        Symbol? icon = null,
        bool selected = false,
        double fontSize = 13,
        double? width = null,
        double? height = null,
        string? tooltip = null)
    {
        Brush background;
        Brush foreground;
        Brush hover;
        Brush pressed;
        Brush border;
        var borderThickness = new Thickness(1);
        var padding = new Thickness(14, 7, 14, 7);
        FontWeight weight = FontWeights.Normal;
        double minWidth = 0;
        double minHeight = 34;

        switch (kind)
        {
            case BtnKind.Primary:
                background = p.Accent;
                foreground = p.OnAccent;
                hover = p.AccentDeep;
                pressed = p.AccentDeep;
                border = p.Accent;
                weight = FontWeights.SemiBold;
                break;
            case BtnKind.Chip:
                background = selected ? p.AccentSoft : p.Transparent;
                foreground = selected ? p.AccentDeep : p.Muted;
                hover = selected ? p.AccentSoft : p.Paper2;
                pressed = selected ? p.AccentSoft : p.Line;
                border = selected ? p.AccentSoft : p.Line;
                padding = new Thickness(11, 5, 11, 5);
                minHeight = 28;
                weight = selected ? FontWeights.SemiBold : FontWeights.Normal;
                break;
            case BtnKind.Nav:
                background = selected ? p.Card : p.Transparent;
                foreground = selected ? p.Ink : p.Muted;
                hover = selected ? p.Card : p.Paper2;
                pressed = p.Line;
                border = selected ? p.Line : p.Transparent;
                padding = new Thickness(14, 7, 14, 7);
                minHeight = 32;
                weight = selected ? FontWeights.SemiBold : FontWeights.Normal;
                break;
            case BtnKind.Icon:
                background = p.Transparent;
                foreground = p.Muted;
                hover = p.Paper2;
                pressed = p.Line;
                border = p.Transparent;
                borderThickness = new Thickness(0);
                padding = new Thickness(0);
                minWidth = width ?? 34;
                minHeight = height ?? 34;
                break;
            case BtnKind.Subtle:
                background = p.Transparent;
                foreground = p.Muted;
                hover = p.Paper2;
                pressed = p.Line;
                border = p.Transparent;
                borderThickness = new Thickness(0);
                break;
            case BtnKind.AddBar:
                background = p.Transparent;
                foreground = p.Muted;
                hover = p.Paper2;
                pressed = p.Line;
                border = p.LineStrong;
                padding = new Thickness(12, 7, 12, 7);
                minHeight = 44;
                break;
            case BtnKind.Danger:
                background = p.Transparent;
                foreground = p.Accent;
                hover = p.AccentSoft;
                pressed = p.AccentSoft;
                border = p.Transparent;
                borderThickness = new Thickness(0);
                break;
            default:
                background = p.Card;
                foreground = p.Ink2;
                hover = p.Paper2;
                pressed = p.Line;
                border = p.Line;
                break;
        }

        var button = new Button
        {
            Background = background,
            Foreground = foreground,
            BorderBrush = border,
            BorderThickness = borderThickness,
            CornerRadius = new CornerRadius(kind == BtnKind.Chip ? 999 : 10),
            Padding = padding,
            FontSize = fontSize,
            FontFamily = BodyFont,
            FontWeight = weight,
            MinWidth = minWidth,
            MinHeight = minHeight,
            Height = height ?? double.NaN,
            Width = width ?? double.NaN,
            VerticalAlignment = VerticalAlignment.Center,
            HorizontalContentAlignment = kind switch
            {
                BtnKind.Icon => HorizontalAlignment.Center,
                BtnKind.AddBar => HorizontalAlignment.Left,
                _ => HorizontalAlignment.Center,
            },
            UseSystemFocusVisuals = false,
        };

        if (widgetContent(button, text, icon, foreground, kind) is { } content)
        {
            button.Content = content;
        }
        if (tooltip is not null)
        {
            ToolTipService.SetToolTip(button, tooltip);
        }
        if (onClick is not null)
        {
            button.Click += (_, _) => onClick();
        }

        // Button 默认模板在悬停/按下时会切回系统主题色，这里用局部资源把状态色钉在应用配色上。
        button.Resources["ButtonBackgroundPointerOver"] = hover;
        button.Resources["ButtonBackgroundPressed"] = pressed;
        button.Resources["ButtonBackgroundDisabled"] = background;
        button.Resources["ButtonForegroundPointerOver"] = foreground;
        button.Resources["ButtonForegroundPressed"] = foreground;
        button.Resources["ButtonForegroundDisabled"] = p.Faint;
        button.Resources["ButtonBorderBrushPointerOver"] = border;
        button.Resources["ButtonBorderBrushPressed"] = border;
        button.Resources["ButtonBorderBrushDisabled"] = border;
        return button;
    }

    private static UIElement? widgetContent(Button button, string? text, Symbol? icon, Brush foreground, BtnKind kind)
    {
        if (kind == BtnKind.Icon || (text is null && icon is not null))
        {
            return new SymbolIcon(icon ?? Symbol.Add) { Foreground = foreground };
        }
        if (icon is null)
        {
            return text is null
                ? null
                : new TextBlock
                {
                    Text = text,
                    Foreground = foreground,
                    FontFamily = BodyFont,
                    FontSize = button.FontSize,
                    TextWrapping = TextWrapping.NoWrap,
                };
        }
        var row = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = 6,
            VerticalAlignment = VerticalAlignment.Center,
        };
        row.Children.Add(new SymbolIcon(icon.Value) { Foreground = foreground });
        if (text is not null)
        {
            row.Children.Add(new TextBlock
            {
                Text = text,
                Foreground = foreground,
                FontFamily = BodyFont,
                FontSize = button.FontSize,
                VerticalAlignment = VerticalAlignment.Center,
            });
        }
        return row;
    }

    public static TextBox Input(Palette p, string placeholder, string value = "", double fontSize = 13)
    {
        return new TextBox
        {
            PlaceholderText = placeholder,
            Text = value,
            FontSize = fontSize,
            FontFamily = BodyFont,
            Background = p.Card,
            Foreground = p.Ink,
            BorderBrush = p.Line,
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(10),
            Padding = new Thickness(12, 8, 12, 8),
            PlaceholderForeground = p.Faint,
            MinHeight = 36,
        };
    }

    public static ComboBox Combo(Palette p, IEnumerable<string> items, int selectedIndex, double fontSize = 13)
    {
        var combo = new ComboBox
        {
            FontSize = fontSize,
            FontFamily = BodyFont,
            Background = p.Card,
            Foreground = p.Ink,
            BorderBrush = p.Line,
            BorderThickness = new Thickness(1),
            CornerRadius = new CornerRadius(10),
            Padding = new Thickness(10, 6, 8, 6),
            MinHeight = 34,
        };
        foreach (var item in items)
        {
            combo.Items.Add(item);
        }
        combo.SelectedIndex = selectedIndex;
        combo.Resources["ComboBoxDropDownBackground"] = p.Card;
        combo.Resources["ComboBoxDropDownForeground"] = p.Ink;
        combo.Resources["ComboBoxDropDownBorderBrush"] = p.Line;
        return combo;
    }

    public static ToggleSwitch Switch(Palette p, bool isOn)
    {
        var toggle = new ToggleSwitch
        {
            IsOn = isOn,
            OnContent = "",
            OffContent = "",
            MinWidth = 0,
            Foreground = p.Ink,
            VerticalAlignment = VerticalAlignment.Center,
            HorizontalAlignment = HorizontalAlignment.Right,
        };
        toggle.Resources["ToggleSwitchFillOn"] = p.Accent;
        toggle.Resources["ToggleSwitchFillOnPointerOver"] = p.Accent;
        toggle.Resources["ToggleSwitchFillOnPressed"] = p.AccentDeep;
        toggle.Resources["ToggleSwitchKnobFillOn"] = p.OnAccent;
        toggle.Resources["ToggleSwitchKnobFillOnPointerOver"] = p.OnAccent;
        toggle.Resources["ToggleSwitchKnobFillOnPressed"] = p.OnAccent;
        return toggle;
    }

    public static void AddAll(StackPanel panel, params UIElement[] children)
    {
        foreach (var child in children)
        {
            panel.Children.Add(child);
        }
    }

    public static void AddAll(Panel panel, params UIElement[] children)
    {
        foreach (var child in children)
        {
            panel.Children.Add(child);
        }
    }
}
