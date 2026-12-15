use thiserror::Error;

/// 领域校验与操作错误。`Display` 输出可直接展示给用户的中文文案。
#[derive(Debug, Error, PartialEq, Eq, Clone)]
pub enum CoreError {
    #[error("请先写下要做什么")]
    EmptyTitle,
    #[error("流程名不能为空")]
    FlowNameEmpty,
    #[error("流程至少需要一个步骤")]
    NoSteps,
    #[error("第 {0} 步的名称不能为空")]
    StepNameEmpty(usize),
    #[error("第 {0} 步的时长必须大于 0")]
    StepDuration(usize),
    #[error("请先选择一个流程")]
    NoFlowSelected,
    #[error("找不到对应的流程")]
    FlowNotFound,
    #[error("找不到对应的任务")]
    TaskNotFound,
    #[error("找不到对应的提醒")]
    ReminderNotFound,
    #[error("该任务已经完成")]
    TaskAlreadyDone,
    #[error("该任务还没有完成")]
    TaskNotDone,
    #[error("提醒时间格式不正确，请使用 HH:MM")]
    BadTime,
    #[error("这个时间已经过了，请选一个之后的时间")]
    TimeInPast,
    #[error("{0}")]
    Other(String),
}
