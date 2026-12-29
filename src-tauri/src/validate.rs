use crate::{
    cli::Provider,
    error::{AppError, AppResult},
    settings::Effort,
};

const MAX_NAME: usize = 80;

pub fn name(raw: &str) -> AppResult<&str> {
    match raw.trim() {
        "" => Err(AppError::Invalid("A name can't be empty".into())),
        name if name.chars().count() > MAX_NAME => {
            Err(AppError::Invalid(format!("A name can have at most {MAX_NAME} characters")))
        }
        name => Ok(name),
    }
}

/// A name as a file or folder can have it.
pub fn file_name(name: &str) -> String {
    let safe: String = name.chars().map(|c| if c == '/' || c == ':' || c.is_control() { '-' } else { c }).collect();
    let short: String = safe.trim().trim_start_matches('.').chars().take(60).collect();
    let short = short.trim();
    if short.is_empty() { "Unnamed".into() } else { short.into() }
}

/// A model as the tools take it with `--model`: an alias like `opus` or a full name. Whether it
/// exists, and whether the account may use it, only the tool can say.
pub fn model(model: Option<&str>) -> AppResult<()> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || "-_.:/@[]".contains(c);
    match model {
        Some(name) if name.is_empty() || name.len() > 120 || name.starts_with('-') || !name.chars().all(allowed) => {
            Err(AppError::Invalid(format!("“{name}” is not the name of a model")))
        }
        _ => Ok(()),
    }
}

pub fn effort(provider: Provider, effort: Option<Effort>) -> AppResult<()> {
    match (provider, effort) {
        (Provider::Claude, Some(Effort::Ultra)) => Err(AppError::Invalid("Claude Code has no effort above max".into())),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::name;

    #[test]
    fn trims_and_limits_names() {
        assert_eq!(name("  სამუშაო ").unwrap(), "სამუშაო");
        assert!(name(" \n").is_err());
        assert!(name(&"ა".repeat(80)).is_ok());
        assert!(name(&"ა".repeat(81)).is_err());
    }
}
