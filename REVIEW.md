# Review guide

Each pull request gets one full review for bugs, maintainability and code reuse. [AGENTS.md](AGENTS.md) holds the rules for the code; this file says how to judge a change against them.

## Labels

**Important** blocks the merge. A finding is Important only if the change does one of these:

- Lets someone see, find or change a dataset they have no access to, or shows that a hidden dataset exists.
- Weakens security in another way, such as leaking a session or key, or letting a failed check through.
- Loses or alters stored data, changes an original or a `ready` version, or breaks an existing database.
- Shows wrong values, colours or positions on a map without saying so.
- Gives a wrong result, crashes, hangs or repeats work in a case a user can reach, including dropped connections, retries and requests at the same time.
- Fails on a file of the largest allowed size, or could not work at 300 GB later, for example by holding it in memory, by failing to resume, or by hitting a limit of S3 or the framework.
- Breaks a rule under "Rules that must hold" in `AGENTS.md`, or a shared contract in the build plan.
- Copies logic that the project, the framework or an installed package already has, where the copies could drift apart.
- Tells the reader something untrue in the documentation.
- Leaves something on a page that a person cannot see, reach or use, on a phone or with a keyboard. See [Pages](#pages).

**Nit** is everything else worth saying: naming, wording, style, optional tidying. Report at most five.

**Pre-existing** is a bug that is older than the pull request.

## Evidence

- Give the file, the line, and the input or steps that cause the failure. Without these, drop the finding.
- Name the type of bug and list every other place in the change that has it.
- If nothing is Important, say so plainly.

## Always check

- Each new or changed route names the right it needs and the correct answer in a file of `app/tests/access-matrix/`. A change to `app/tests/access-levels.json` matches the tables in `docs/plans/release-1.md`, `docs/plans/release-2.md` and `docs/plans/release-3.md`, not just what the code does.
- Every refusal for lack of access looks the same as for a missing dataset: status, headers and body, in HTML, Inertia and JSON.
- Sizes, names, coordinates and tile numbers from outside are checked before use.
- A file that is damaged, empty or not what its name says ends as `failed` with a readable reason.
- No-data, NaN, padding added by conversion and a missing coordinate system are handled.
- Lists from S3 are read page by page, and steps that may be repeated after a lost answer are safe to repeat.
- Work that is cancelled or fails cleans up its temporary files and unfinished uploads.
- A bug fix has a test that fails without it.
- No new environment variable holds a value that could change while the system runs. That is a setting, and a variable for it is an Important finding.
- Laravel code uses functions that exist in the pinned version of Laravel for Rust.
- The design, the build plan, the READMEs and the guide (`docs/guide.md` and `docs/guide/`) still match the code.

## Pages

Do this when a change adds a page or changes what one shows, also through a shared component, a layout or a stylesheet. Reading the code is not enough: open the page in the running app.

**How**

- Look at 360 (phone), 768 (tablet) and 1280 pixels (desktop) wide. Use a browser that acts as a phone at 360, with touch.
- Look in the light and the dark theme, at least at phone and desktop width.
- Use data that strains the page: a long title, a long file name without spaces, an empty list, a long list, a refused form and, where it applies, work that is slow or has failed.
- Go through the whole task, not only the page: how a person gets there, does it and gets back.
- Add a new page to the pages that `tests/e2e/slice.spec.ts` passes to `fits`, which also checks its accessibility.
- Take screenshots at phone and desktop width and look at each one. Do not commit them.
- Say in the review summary which pages, widths and themes you looked at. If you could not run the app, say that instead.

**Important**

- The page scrolls sideways. A wide table, code block or map scrolls inside its own box, or its rows stack.
- Text or a control is cut off, covered or off the screen. A dialog or menu that is taller than the screen scrolls and can be closed.
- An action works only with a mouse, for example on hover.
- A control is smaller than 24 by 24 CSS pixels and close to another one.
- A map takes every touch, so that the page cannot be scrolled past it, or its popup does not fit and cannot be closed.
- A field or an icon button has no name, the focus cannot be seen, or text is too faint to read in either theme (under 4.5 to 1, or 3 to 1 for large text).
- A refused form does not say what is wrong where the person can see it, or an action can be sent twice while it runs.

**Nit:** spacing, alignment, wording and layout that works but could be nicer. A change of layout or of the steps of a task that is a matter of taste is the maintainer's choice.

## Do not report

- What CI already checks, such as formatting, lints and types.
- Lock files and build output.
- Test code that breaks a rule on purpose.
- Limits that the design or the build plan states as deliberate.
- Findings already raised on the pull request, unless the fix is wrong.

## Rounds

- Fix every Important finding, including every other case of the same bug, then review again.
- Rounds two and three cover only what changed since the last round. Stop at the first round without Important findings.
- If Important findings remain after round three, stop. Rethink the approach or split the pull request.
- Fix Nits and Pre-existing findings when that is cheap, or open an issue. Never describe an unfixed security hole in public; tell the maintainer privately.
