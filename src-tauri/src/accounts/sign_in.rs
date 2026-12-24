//! Sign-ins that are waiting for the person to finish in their browser. The account's own tool
//! runs the whole exchange; Crewisle only knows whether its process is running and how it ended.

use std::{
    collections::HashMap,
    io::{self, Read},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use serde::Serialize;

use crate::{
    error::{AppError, AppResult},
    process,
};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum SignInState {
    InProgress,
    Failed { problem: String },
}

enum Attempt {
    Running { number: u64, child: Child },
    Failed { problem: String },
}

#[derive(Default)]
struct Attempts {
    last_number: u64,
    by_account: HashMap<String, Attempt>,
}

#[derive(Default, Clone)]
pub struct SignIns(Arc<Mutex<Attempts>>);

impl SignIns {
    fn lock(&self) -> MutexGuard<'_, Attempts> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn state(&self, account_id: &str) -> Option<SignInState> {
        self.lock().by_account.get(account_id).map(|attempt| match attempt {
            Attempt::Running { .. } => SignInState::InProgress,
            Attempt::Failed { problem } => SignInState::Failed { problem: problem.clone() },
        })
    }

    /// Starts `command` and calls `on_end` with its success, unless it was cancelled.
    pub fn start(
        &self,
        account_id: &str,
        mut command: Command,
        on_end: impl FnOnce(bool) + Send + 'static,
    ) -> AppResult<()> {
        let mut attempts = self.lock();
        if let Some(Attempt::Running { .. }) = attempts.by_account.get(account_id) {
            return Err(AppError::Invalid("A sign-in for this account is already open".into()));
        }

        let (mut output, writer) = io::pipe()?;
        // Claude Code also reads stdin, for a pasted code, so its pipe stays open in `child`.
        command.stdin(Stdio::piped()).stdout(writer.try_clone()?).stderr(writer);
        let child = process::spawn(&mut command)?;
        drop(command); // Holds the write ends; without this the output would never end.

        attempts.last_number += 1;
        let number = attempts.last_number;
        attempts.by_account.insert(account_id.to_owned(), Attempt::Running { number, child });

        let (sign_ins, account_id) = (self.clone(), account_id.to_owned());
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = output.read_to_end(&mut bytes);
            if let Some(success) = sign_ins.finish(&account_id, number, &String::from_utf8_lossy(&bytes)) {
                on_end(success);
            }
        });
        Ok(())
    }

    fn finish(&self, account_id: &str, number: u64, output: &str) -> Option<bool> {
        let mut attempts = self.lock();
        match attempts.by_account.get_mut(account_id) {
            Some(Attempt::Running { number: current, child }) if *current == number => {
                let success = child.wait().is_ok_and(|status| status.success());
                if success {
                    attempts.by_account.remove(account_id);
                } else {
                    let problem = last_message(output);
                    attempts.by_account.insert(account_id.to_owned(), Attempt::Failed { problem });
                }
                Some(success)
            }
            _ => None,
        }
    }

    /// Ends a running sign-in, or clears the message a failed one left.
    pub fn cancel(&self, account_id: &str) {
        let attempt = self.lock().by_account.remove(account_id);
        if let Some(Attempt::Running { mut child, .. }) = attempt {
            process::end(&mut child);
        }
    }

    pub fn cancel_all(&self) {
        let accounts: Vec<_> = self.lock().by_account.keys().cloned().collect();
        accounts.iter().for_each(|account_id| self.cancel(account_id));
    }
}

/// The last thing the tool said, without its prompt and never its sign-in link.
fn last_message(output: &str) -> String {
    output
        .lines()
        .map(|line| line.rsplit("prompted >").next().unwrap_or(line).trim())
        .rfind(|line| !line.is_empty() && !line.contains("://"))
        .unwrap_or("It closed before the sign-in finished")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::last_message;

    #[test]
    fn reports_the_reason_without_the_link() {
        let output = "Opening browser\nhttps://claude.ai/oauth?state=x\nPaste code here if prompted > Login failed: denied\n";
        assert_eq!(last_message(output), "Login failed: denied");
        assert!(last_message("https://claude.ai/oauth?state=x\n").contains("closed before"));
    }
}
