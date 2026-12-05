//! Choices offered by the settings window's pop-up menus.

/// A pop-up menu option: the stored value and its label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice<T> {
    pub value: T,
    pub label: String,
}

const VISIBLE_ROW_OPTIONS: [usize; 8] = [4, 5, 6, 7, 8, 10, 12, 15];
const HISTORY_LIMIT_OPTIONS: [usize; 6] = [50, 100, 200, 500, 1_000, 2_000];
/// Retention in days; `0` means unlimited.
const RETENTION_OPTIONS: [(u64, &str); 7] =
    [(1, "24時間"), (7, "1週間"), (30, "1か月"), (90, "3か月"), (180, "6か月"), (365, "1年"), (0, "無期限")];

pub fn visible_rows(current: usize) -> Vec<Choice<usize>> {
    with_current(VISIBLE_ROW_OPTIONS.iter().map(|&n| choice(n, format!("{n}行"))).collect(), current, |n| {
        format!("{n}行")
    })
}

pub fn history_limits(current: usize) -> Vec<Choice<usize>> {
    with_current(
        HISTORY_LIMIT_OPTIONS.iter().map(|&n| choice(n, format!("{n}件"))).collect(),
        current,
        |n| format!("{n}件"),
    )
}

pub fn retention_days(current: u64) -> Vec<Choice<u64>> {
    with_current(
        RETENTION_OPTIONS.iter().map(|&(days, label)| choice(days, label.to_string())).collect(),
        current,
        |days| format!("{days}日"),
    )
}

fn choice<T>(value: T, label: String) -> Choice<T> {
    Choice { value, label }
}

/// Appends the current value when it is not one of the standard options
/// (e.g. a custom number typed into the config file), so it stays selectable.
fn with_current<T: Copy + PartialEq>(
    options: Vec<Choice<T>>,
    current: T,
    label: impl Fn(T) -> String,
) -> Vec<Choice<T>> {
    if options.iter().any(|c| c.value == current) {
        return options;
    }
    options.into_iter().chain(std::iter::once(choice(current, label(current)))).collect()
}

/// Index of `value` in `choices`, if present.
pub fn index_of<T: PartialEq>(choices: &[Choice<T>], value: &T) -> Option<usize> {
    choices.iter().position(|c| c.value == *value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_value_is_found_without_extra_entry() {
        let choices = history_limits(200);
        assert_eq!(choices.len(), HISTORY_LIMIT_OPTIONS.len());
        assert_eq!(choices[index_of(&choices, &200).unwrap()].label, "200件");
    }

    #[test]
    fn custom_value_is_appended() {
        let choices = history_limits(333);
        assert_eq!(choices.last().unwrap(), &Choice { value: 333, label: "333件".into() });
    }

    #[test]
    fn retention_labels_are_human_friendly() {
        let choices = retention_days(90);
        assert_eq!(choices[index_of(&choices, &90).unwrap()].label, "3か月");
        assert_eq!(choices[index_of(&choices, &0).unwrap()].label, "無期限");
        assert_eq!(retention_days(45).last().unwrap().label, "45日");
    }

    #[test]
    fn visible_rows_include_default() {
        let choices = visible_rows(8);
        assert!(index_of(&choices, &8).is_some());
    }
}
