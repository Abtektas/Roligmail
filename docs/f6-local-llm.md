# F6: local mail summaries (feature note)

Status: requested on 2026-12-22. **On the Mac: written on 2026-12-23** with Apple's own model (option A), see [the first version](#first-version-on-the-mac). **On Linux: written on 2026-12-29** with a model in llama.cpp or in the user's own Ollama, together with translation: see [Linux: translation and summaries](#linux-translation-and-summaries). On Windows, for which there is no Roligmail yet, a small model inside Roligmail (option B), optional and chosen at installation; which model is decided by measurement. Background and the first model evaluation: [design §13](2026-12-10-gmail-client-design.md).

## Request

Summarise mail with a model that runs on the Mac: Apple's own model, or a very small one that ships with Roligmail and only summarises. The user should not have to install or run anything else.

A summary is **one or two sentences**: a quick overview of who wants what, so the user can decide whether to open the mail. It does not have to hold every detail.

This changes the earlier plan, in which Ollama is the provider.

## Rules that stay

- Mail content never leaves the machine. Apple's Private Cloud Compute model is therefore out, also as a fallback.
- The UI never waits for the model. Only new and opened messages are summarised.
- The model gets no tools, and its output is shown as plain text: a mail can contain instructions meant for the model.
- Summaries are stored in their own table with a version, so they can be made again.

## Options

| | A. Apple on-device | B. Gemma 4 E2B in the app | C. Fine-tuned 270M model | D. Ollama (earlier plan) |
|---|---|---|---|---|
| Download by Roligmail | none | about 3.4 GB (Q4) | about 0.3 GB, estimate | none, but the user installs Ollama and a 6.6 GB model |
| Memory | managed by macOS | about 2.3 GB while running | small, not measured | about 3.9 GB while running (e4b) |
| Turkish, Norwegian, English | supported | measured | needs training for each | measured |
| Quality in our evaluation | main point 42 of 45, 5 errors in 45 | coverage 0.83, 3 errors in 45 | not measured, likely the weakest | coverage 0.94, 1 error in 45 (e4b) |
| Main work | Swift bridge | inference engine, download, unloading | training data and training | HTTP client |
| Main risk | not on every Mac; changes with macOS | size and memory pressure | wrong or invented facts | an extra app for the user |

The figures for B and D are from the evaluation of 2026-12-17, which ran both models through Ollama. An embedded engine has to be measured again.

## First version on the Mac

**Measured on 2026-12-23** with the 45 masked messages (15 each in Turkish, Norwegian and English), blind grading:

| | Apple's model | Gate |
|---|---|---|
| Main point right | 42 | |
| Sender and main point right | 40 | 41 |
| Something wrong or invented | 5 (Turkish 0, Norwegian 2, English 3) | 3 |
| Right language, at most two sentences | 45 | 45 |
| Refused | 0 | |
| Time, median | 1.4 s | |

- It misses the gate by a little. The same graders found 6 errors for Gemma 4 E2B. Decision of the user: build it, and mark each summary as possibly wrong.
- The first prompt (the one for Gemma) failed. The result above needs cleaned text, a guided answer with the fields `sender` and `summary`, and greedy sampling. That prompt was chosen on the same 45 messages, so **measure again with new messages before a release**, also because hidden text is now left out.

**Decisions**

- Above the opened mail only, not in the list or in notifications. One for each message, in the language of the mail.
- Only for mails of 300 letters or more in English, Norwegian Bokmål or Turkish, the languages that were measured. Never for spam or drafts.
- The card has its full height as soon as the mail opens, so that the mail does not move when the summary comes. Whether one will come is a guess from the stored mail (`expects_summary`), as the text that WebKit shows is known only later. On 300 recent real mails (2026-12-25) the guess was right for 283; for 10 the card closed again, for 6 it came late, and 1 sent no text.
- A mail that gets no summary shows no card. If the model gives no answer, one line in the card says so: closing it would move the mail. The setting is on at first; off makes none and shows none.
- Settings > Summaries has: when (on opening, on request, off), the length, the shortest mail, and the language. The choices for length and shortest mail are kept with a summary, so a change makes it again.
- A summary in the user's own language is made in the language of the mail and then translated by macOS. Asked to write in another language (2026-12-24, 4 made-up mails, 3 languages), the model stayed in the language of the mail in 4 of 8 cases, and one Turkish summary had a month that was not in the mail.
- A mail can hold text that its reader cannot see but a model would follow. So the model gets only what WebKit shows: the script of the mail frame (`render/frame.js`) walks the laid out page and sends that text to the window. Text over a picture or a gradient is left out, as its colour cannot be compared. Not found: text under something else. Rebuilding the CSS rules in Rust was tried first and dropped: it missed many ways to hide text, and a long selector could crash the app. The model has no tools and its answer is shown as plain text.
- Folded history is not part of what is shown, so it is not summarised. A mail that opens already translated gets only a kept summary.
- `summaries.version` is the version of our prompt and text (`summary::VERSION`), not of the model: macOS does not tell when its model changes.
- One summary at a time; closing the mail stops it.

**Where:** `apple-bridge` (Swift), `core/src/summary.rs`, `store/summaries.rs` (migration 11), `src-tauri/src/summary.rs`, `Summary.svelte`, `render/frame.js`. `cargo test -p roligmail-core --test summary_macos -- --ignored --nocapture` runs the real model on made-up mails; `--test frame_text -- --ignored` runs the frame script in WebKit.

## Apple's model, checked on 2026-12-22

- `SystemLanguageModel` in the Foundation Models framework. Each Mac has one of two variants: AFM Core (3 billion parameters, 4K to 8K tokens of context) or AFM Core Advanced (20 billion, 8K). Apple lists more storage for Macs with M3 or later and at least 12 GB of memory, which points to the larger variant there; read `variant` at run time.
- `supportedLanguages` on macOS 27.3 contains `tr-TR`, `nb-NO` and English.
- On the development Mac (M4, 16 GB, macOS 27.3) the model reported `modelNotReady` at first, and was ready on 2026-12-23 (AFM Core Advanced, 8192 tokens) after Siri was turned on. Apple names a download in progress as the usual cause, and also requires the device and Siri languages to match.
- It needs an availability check at each start, and long threads must be cut to fit the context.
- Apple's guardrails check input and output, so some mails may be refused. "No summary" must be a normal state.
- The model changes with macOS updates: keep the evaluation set and run it again after one.
- It is a Swift-only API. Either a small Swift library of our own or a crate such as `foundation-models` (0.12.4, not reviewed).

## Proposed order

1. **Measure.** (Done.) Run the 45-message evaluation set through Apple's model. Nothing is built before this. Gate, checked for each language:
   - The main point is right: who writes, and what they want or report. Proposed limit: 41 of 45.
   - Nothing is invented or wrong: at most 3 of 45, as with E2B.
   - At most two sentences, in the right language.

   Coverage of all facts, the main figure of the first evaluation, is recorded but no longer decides.
2. **First version with A.** (Done, without a provider interface: there is one provider.) `core::ai` with one provider, the summary table, a summary above an opened message, a setting to turn it off. No summary on a Mac without the model.
3. **Then decide on B for the Mac.** Only if Apple's model misses the gate or too many Macs lack it. The model file is downloaded on request and is not part of the app bundle.
4. **C only as an experiment,** if B turns out too heavy. Llama.cpp and the summary table from the earlier steps can be reused.

On Linux, B runs in a server beside Roligmail, and D is there for who has Ollama already. Neither is offered on the Mac.

## Linux: translation and summaries

Written on 2026-12-29. A model runs on the same computer: in the llama.cpp that Roligmail installs with it when the user agrees, or in an Ollama of the user. It is off until then.

**Where:** `core/src/ai.rs` (macOS or a local model), `local_model.rs` (the client for both servers), `language.rs` (the language of a mail), `src-tauri/src/settings.rs` (`ModelChoice`), `LocalModel.svelte`. The installation: `core/src/llama.rs` (the program and the model), `Server::pull` (a model for the user's Ollama), `src-tauri/src/install_model.rs` (the commands and the test), `engine.rs` (runs the program), `ModelDialog.svelte`.

### Installing the model

- **Optional.** Roligmail asks once, after the first sign-in, and names the model, the program, the size of the download, the place, the free space and the memory. A no is kept; Settings offers it later, with a test and a way to delete it.
- **Where an Ollama of the user answers,** it gets the model, and nothing else is installed. It keeps the model when Roligmail is removed.
- **Else Roligmail gets llama.cpp and the file of the model.** The program is the build with Vulkan from the releases on GitHub (33 MB); of the archive only the server and its libraries are unpacked. The model comes from Ollama's library, whose files are asked for by their SHA-256, without the parts for pictures and sound. The version, the sums and the sizes of all files are in the code, and nothing is used before its sum is right. To take a newer version, change them together and run the measurement below; Settings then shows "Update".
- All of it goes into `llama` in the data folder. Deleting the model deletes the folder.
- The program runs while Roligmail runs and ends with it, also after a crash. It listens at a socket in the runtime folder of the user (`XDG_RUNTIME_DIR`) and at no port, so no web page and no other user can ask it. It writes no log and works with low priority.
- After a minute without a mail it frees the model and the text of the last one. The next mail loads it again, which took about 2 s here.
- If it ends with the graphics card in use, it is started again without. If it does not start then either, it is left alone until the next start of Roligmail.
- A broken download goes on where it stopped. A cancel deletes what came.

**Why not Ollama?** The first version, of the same day, installed Ollama. It needed 6 GB instead of 3.5 GB and took 598 s instead of 219 s for the 9 mails below. It was in no release; who ran a build of it can delete the folder `ollama` in the data folder.

### Decisions

- **Only this computer.** The address of an Ollama must be a loopback one; `localhost` is not looked up, no proxy is used and no redirect followed. The core checks this, not only the window.
- **No model in the cloud.** Ollama lists such models beside the local ones. They are recognised by `remote_model`, `remote_host`, their name and their tiny size, and are left out. Each request looks again before it sends a text.
- Without a server or the model, a mail shows neither a card nor a bar, and no error.
- Each text of a translation has a key of its own in a JSON object, and the format is forced on the model, so none is lost or changes its place. If an answer is still of no use, the texts go one by one.
- A model that thinks first is told not to. The temperature is 0.
- Closing the mail ends the connection, and the server then stops.
- Kept texts carry a number made from the name of the model, so another model makes them again. An update of a model under the same name does not.
- The language comes from `whatlang`, with a list of words to tell Norwegian from Danish, which it confused. In pieces of 120 letters from Universal Dependencies, 383 of 500 Norwegian ones were found and none was taken for Danish; the others got no answer. `lingua` found more but took Catalan, Romanian and Icelandic for other languages, and adds about 100 MB.
- The script that finds the visible text (`render/frame.js`) was run in WebKitGTK 2.52. One way to hide text got through there, a small `zoom`; it is closed now.

### Models tried on Linux

On 2026-12-29, on 4 processor cores without a graphics card: 9 made-up mails, 3 in each of English, Norwegian and Turkish, one summary and one translation of each. Claude read the results and knew which model wrote them, so this is a first look and not the evaluation used for Apple's model.

With llama.cpp b13805:

| Model | Download | Memory at work, asleep | Summary | Translation | What was wrong |
|---|---|---|---|---|---|
| Qwen 3.5 0.8B | 0.8 GB | 1.9 GB, 0.9 GB | 3 to 7 s | 7 to 10 s | Not usable: 4 of 9 mails were left in their language, one got no translation after 60 s, one summary said 14 days instead of 7 |
| Qwen 3.5 2B | 2.0 GB | 3.0 GB, 0.9 GB | 6 to 11 s | 13 to 25 s | One mail not translated, wrong weekdays and months, “200 %” for 200 kroner |
| Granite 4.2 3B | 2.2 GB | 4.9 GB, 0.5 GB | 8 to 23 s | 21 to 45 s | One mail not translated, one in broken Turkish, wrong weekdays |
| **Gemma 4 E2B** | 3.5 GB | 4.4 GB, 0.16 GB | 7 to 9 s | 12 to 23 s | Small slips in translations, as with Ollama |
| Gemma 4 E4B | 5.5 GB | 7.3 GB, 0.15 GB | 11 to 19 s | 24 to 38 s | The best; small slips only |

The Gemma models ran with the settings of Roligmail, the others with the defaults of llama.cpp, once each. The file of Ministral 3 3B did not load.

Before that, with Ollama 0.33.3:

| Model | Download | Summary | Translation | What was wrong |
|---|---|---|---|---|
| Gemma 3 1B | 0.8 GB | 7 to 11 s | 12 to 17 s | Not usable: 4 of 9 mails were not translated at all, Danish and Swedish instead of Norwegian, wrong facts in summaries. It followed an instruction hidden in a mail and wrote that the reader had won a prize |
| Gemma 3 4B | 3.4 GB | 17 to 28 s | 33 to 43 s | Wrong facts or words in at least 5 of 9 translations, such as a match on Monday instead of Sunday and a month that was not in the mail |
| **Gemma 4 E2B** | 4.6 GB | 18 to 36 s | 30 to 54 s | Small slips in translations; one summary mixed up who needs help, one wrote “five,200 kroner” |
| Gemma 4 E4B | 6.6 GB | 24 to 55 s | 45 to 81 s | The best; small slips only |

- **Recommended: `gemma4:e2b`.** It takes about half the time of E4B, and less memory, for nearly the same result. E4B is the better choice on a fast computer. The settings offer every local model that Ollama has.
- The Gemma models from 3 4B up translated the instruction like any other text. Every link was kept; where a model loses the marks of a link, it is listed below its text.
- The same slip came from Gemma 3 4B and both Gemma 4 models, with either server: a Turkish “we brought your parcel to your address, but nobody was home” became “we delivered your parcel”. The original of a translated mail is one click away.
- Not measured: a graphics card, EuroLLM, and real mail.

`ROLIGMAIL_MODEL=gemma4:e2b cargo test -p roligmail-core --test local_model_live -- --ignored --nocapture` writes the texts and times for any model of an Ollama. With `ROLIGMAIL_SOCKET` it asks the llama.cpp at that socket; its `--alias` is the name of the model. `engine.rs` has the other arguments.

## Option B: a model inside Roligmail

For Windows. On Linux the same engine runs since 2026-12-29 as a program beside Roligmail, see [above](#linux-translation-and-summaries). Windows first needs a version of Roligmail itself.

**One engine for both systems:** llama.cpp, with one model and one set of prompts. A program of its own, as on Linux, can crash or run out of memory without Roligmail.

Gemma 4 E2B is large for a feature that only summarises, so smaller models are measured first. All of these are downloads of a Q4 file; sizes, licences and languages are from Hugging Face on 2026-12-22:

| Model | Download | Licence | Turkish and Norwegian | Measured by us |
|---|---|---|---|---|
| Gemma 3 1B | 0.81 GB | Gemma terms | not listed on the page read | not usable, see [the models tried on Linux](#models-tried-on-linux) |
| EuroLLM 1.7B | 1.05 GB | Apache 2.0 | both listed | no |
| Ministral 3 3B | 2.15 GB | Apache 2.0 | neither among its 11 listed languages | no |
| Gemma 4 E2B | about 3.4 GB | Apache 2.0 | yes, in our evaluation | coverage 0.83, 3 errors in 45 |

- **First candidate: EuroLLM 1.7B**. Same 45 messages and same gate as for Apple's model. The smallest one that passes is used; if none does, Gemma 4 E2B.
- Missing details are fine in an overview, which helps the small models. A wrong summary is worse than none, so the limit on errors is not raised to save space.
- Left out: Tiny Aya 3.35B (non-commercial licence), Salamandra 2B (lists only Nynorsk, no Turkish), Borealis 1B (Norwegian only).
- The GPU is used where possible, otherwise the CPU. Speed on a CPU is not measured.

**Optional at installation.** The model is never part of the installer file.

- Windows: a checkbox in the installer, "Mail summaries (downloads about N GB)", off by default. It only records the choice; Roligmail downloads the file at its first start, with progress, resume and a checksum.
- Linux packages have no such page, so Roligmail asks the same question at its first start.
- The settings can turn it on later, or off, which also deletes the file.
- With too little memory: no summary, or a server of the user's own (option D).

Looked at and not proposed as the base:

- **Phi Silica** (built into Windows): needs a Copilot+ PC or a recent NVIDIA or AMD GPU with at least 6 GB, not a CPU. The only language list found (Microsoft, December 2024) has neither Turkish nor Norwegian. It could be added later as a second provider.
- **Foundry Local** (Microsoft; Windows, Linux and macOS, with a Rust SDK): would save us the engine and the download code. Gemma was not confirmed in its catalogue. Compare it with llama.cpp before writing engine code.
- **Linux** has no model of its own that an app can rely on.

A third provider goes beside the two in `core/src/ai.rs`.

## Sources

- [Detecting available Apple Foundation Models](https://developer.apple.com/documentation/foundationmodels/detecting-available-apple-foundation-models)
- [Apple Intelligence requirements and languages](https://support.apple.com/en-us/121115)
- [Improving the safety of generative model output](https://developer.apple.com/documentation/foundationmodels/improving-the-safety-of-generative-model-output)
- [EuroLLM 1.7B](https://huggingface.co/utter-project/EuroLLM-1.7B-Instruct), [Gemma 3 1B](https://huggingface.co/google/gemma-3-1b-it), [Ministral 3 3B](https://huggingface.co/mistralai/Ministral-3-3B-Instruct-2512), [Gemma 4 E2B](https://huggingface.co/google/gemma-4-E2B-it)
- [Gemma 4 E2B GGUF sizes (third party)](https://huggingface.co/unsloth/gemma-4-E2B-it-GGUF)
- [Phi Silica requirements](https://learn.microsoft.com/en-us/windows/ai/apis/phi-silica), [Phi Silica languages (2024)](https://blogs.windows.com/windowsexperience/2024/12/06/phi-silica-small-but-mighty-on-device-slm/)
- [Foundry Local](https://devblogs.microsoft.com/foundry/foundry-local-ga/), [its Rust SDK](https://docs.rs/crate/foundry-local-sdk/1.2.2)
- [Gemma 3 270M](https://developers.googleblog.com/en/introducing-gemma-3-270m/)
