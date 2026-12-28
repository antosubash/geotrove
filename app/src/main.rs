use std::process::ExitCode;

use app::services::questions::ANSWER_QUESTION;

// mimalloc handles a server's many small, short-lived allocations across threads faster than the system allocator...
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    // Before anything of the app starts: this process only reads one table, and knows no setting or secret.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|argument| argument == ANSWER_QUESTION)
    {
        return geotrove_tables::answer_question();
    }

    app::configure().run()
}
