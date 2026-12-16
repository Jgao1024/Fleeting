using System.Text.Json.Serialization;

namespace Fleeting.Backend;

public sealed class WindowGeometryView
{
    public float X { get; set; }
    public float Y { get; set; }
    public float W { get; set; }
    public float H { get; set; }
}

public sealed class CardPositionView
{
    public float X { get; set; }
    public float Y { get; set; }
}

public sealed class SettingsView
{
    public bool Autostart { get; set; }
    public bool MorningBrief { get; set; }
    public bool Notifications { get; set; }
    public bool CloseToTray { get; set; }
    public bool DesktopCard { get; set; }
    public bool CardTopmost { get; set; }
    public string Theme { get; set; } = "auto";
    public string PhaseLabel { get; set; } = "";
    public string PhaseKey { get; set; } = "day";
    public WindowGeometryView? MainWindow { get; set; }
    public CardPositionView? CardPos { get; set; }
}

public sealed class NextView
{
    public string Name { get; set; } = "";
    public string DurationLabel { get; set; } = "";
}

public sealed class TaskView
{
    public string Id { get; set; } = "";
    public string Title { get; set; } = "";
    public string FlowName { get; set; } = "";
    public int StepNo { get; set; }
    public int StepTotal { get; set; }
    public string StepName { get; set; } = "";
    public NextView? Next { get; set; }
    public string DueLabel { get; set; } = "";
    public string Remaining { get; set; } = "";
    public string OverdueShort { get; set; } = "";
    public bool Overdue { get; set; }
    public int Priority { get; set; }
    public long DueAtMs { get; set; }
    public bool Pulse { get; set; }
}

public sealed class ReminderView
{
    public string Id { get; set; } = "";
    public string Title { get; set; } = "";
    public string TimeLabel { get; set; } = "";
    public string RepeatLabel { get; set; } = "";
    public string RepeatKey { get; set; } = "";
    public bool Passed { get; set; }
}

public sealed class DoneView
{
    public string Id { get; set; } = "";
    public string Title { get; set; } = "";
    public string FlowName { get; set; } = "";
    public int Steps { get; set; }
    public string CompletedLabel { get; set; } = "";
    public long CompletedAtMs { get; set; }
}

public sealed class TodayView
{
    public string DateKey { get; set; } = "";
    public string DateLabel { get; set; } = "";
    public string Summary { get; set; } = "";
    public int TaskCount { get; set; }
    public int ReminderCount { get; set; }
    public int OverdueCount { get; set; }
    public List<TaskView> Tasks { get; set; } = [];
    public List<ReminderView> Reminders { get; set; } = [];
}

public sealed class AllView
{
    public List<TaskView> Active { get; set; } = [];
    public List<DoneView> Done { get; set; } = [];
    public int DoneCount { get; set; }
}

public sealed class ReviewEntryView
{
    public string Id { get; set; } = "";
    public string TimeLabel { get; set; } = "";
    public string Kind { get; set; } = "";
    public string KindLabel { get; set; } = "";
    public string Title { get; set; } = "";
    public string Detail { get; set; } = "";
}

public sealed class ReviewDayView
{
    public string DateKey { get; set; } = "";
    public string Label { get; set; } = "";
    public int Count { get; set; }
    public List<ReviewEntryView> Entries { get; set; } = [];
}

public sealed class ReviewRangeView
{
    public string Key { get; set; } = "";
    public string Label { get; set; } = "";
}

public sealed class ReviewView
{
    public string Range { get; set; } = "week";
    public string RangeLabel { get; set; } = "";
    public List<ReviewRangeView> Ranges { get; set; } = [];
    public List<ReviewDayView> Days { get; set; } = [];
    public string Summary { get; set; } = "";
    public bool Empty { get; set; }
}

public sealed class FlowStepView
{
    public string Name { get; set; } = "";
    public uint Minutes { get; set; }
    public string DurationLabel { get; set; } = "";
}

public sealed class FlowView
{
    public string Id { get; set; } = "";
    public string Name { get; set; } = "";
    public List<FlowStepView> Steps { get; set; } = [];
    public int Used { get; set; }
    public uint TotalMinutes { get; set; }
    public string Meta { get; set; } = "";
}

public sealed class ToastView
{
    public long Id { get; set; }
    public string Title { get; set; } = "";
    public string Detail { get; set; } = "";
    public string Kind { get; set; } = "info";
    public bool Undoable { get; set; }
    public long RemainingMs { get; set; }
    public long TtlMs { get; set; }
}

public sealed class Snapshot
{
    public string AppName { get; set; } = "";
    public string Version { get; set; } = "";
    public long NowMs { get; set; }
    public string DataDir { get; set; } = "";
    public string DbPath { get; set; } = "";
    public string? DbError { get; set; }
    public SettingsView Settings { get; set; } = new();
    public string Phase { get; set; } = "day";
    public string? BriefBanner { get; set; }
    public TodayView Today { get; set; } = new();
    public AllView All { get; set; } = new();
    public ReviewView Review { get; set; } = new();
    public List<FlowView> Flows { get; set; } = [];
    public ToastView? Toast { get; set; }
    public bool CanUndo { get; set; }
    public long UndoRemainingMs { get; set; }
    public List<string> PulseIds { get; set; } = [];
    public int TrayCount { get; set; }
    public bool DesktopCard { get; set; }
    public bool CardTopmost { get; set; }
}

public sealed class ReminderPreviewView
{
    public string Text { get; set; } = "";
    public bool Valid { get; set; }
}

public sealed class BackendException : Exception
{
    public BackendException(string message) : base(message) { }
}
