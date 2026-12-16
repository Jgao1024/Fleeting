using Microsoft.UI.Xaml.Controls;
using Windows.Foundation;

namespace Fleeting.UI;

/// <summary>按可用宽度自动换行的子项面板，用于标签和步骤胶囊。</summary>
public sealed class WrapPanel : Panel
{
    public double HorizontalSpacing { get; set; }
    public double VerticalSpacing { get; set; }

    protected override Size MeasureOverride(Size availableSize)
    {
        var width = double.IsInfinity(availableSize.Width) ? double.PositiveInfinity : availableSize.Width;
        var x = 0.0;
        var y = 0.0;
        var rowHeight = 0.0;
        var maxWidth = 0.0;

        foreach (var child in Children)
        {
            child.Measure(new Size(double.PositiveInfinity, double.PositiveInfinity));
            var desired = child.DesiredSize;
            if (x > 0 && x + desired.Width > width)
            {
                x = 0;
                y += rowHeight + VerticalSpacing;
                rowHeight = 0;
            }
            rowHeight = Math.Max(rowHeight, desired.Height);
            maxWidth = Math.Max(maxWidth, x + desired.Width);
            x += desired.Width + HorizontalSpacing;
        }

        return new Size(
            double.IsInfinity(width) ? maxWidth : Math.Min(maxWidth, width),
            y + rowHeight);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        var x = 0.0;
        var y = 0.0;
        var rowHeight = 0.0;
        var width = finalSize.Width;

        foreach (var child in Children)
        {
            var desired = child.DesiredSize;
            if (x > 0 && x + desired.Width > width)
            {
                x = 0;
                y += rowHeight + VerticalSpacing;
                rowHeight = 0;
            }
            child.Arrange(new Rect(x, y, desired.Width, desired.Height));
            rowHeight = Math.Max(rowHeight, desired.Height);
            x += desired.Width + HorizontalSpacing;
        }
        return new Size(width, y + rowHeight);
    }
}
