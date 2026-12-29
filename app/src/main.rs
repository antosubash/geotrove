use std::process::ExitCode;

use app::services::features::ANSWER_FEATURES;
use app::services::questions::ANSWER_QUESTION;

// mimalloc handles a server's many small, short-lived allocations across threads faster than the system allocator...
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    // Before anything of the app starts: such a process only reads the files it is given, and knows no setting or
    // secret.
    match std::env::args_os().nth(1) {
        Some(argument) if argument == ANSWER_QUESTION => return geotrove_tables::answer_question(),
        Some(argument) if argument == ANSWER_FEATURES => return geotrove_features::answer_features(),
        _ => {}
    }

    app::configure().run()
}
