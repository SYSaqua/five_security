# five_security

A Windows desktop app that scans FiveM servers and single resources for security and performance problems. It reads
files locally and never runs the scanned code. Only the optional AI check uses the network, and it shows you the text before
it sends anything. The interface is in English. You can switch it to German in the settings.

## What it checks

| Rules | Topic |
|---|---|
| SEC-01, SEC-02 | Unchecked client values that reach money, items, vehicles or jobs; admin actions without a permission check |
| SEC-03 | SQL built from strings |
| SEC-04 | Backdoors: remote or hidden code, payloads in fonts and images, stolen server keys, hard-coded admins ([all patterns](docs/tech/BACKDOORS.md), German) |
| SEC-05, SEC-06 | State bags, entity lockdown and risky settings in `server.cfg` |
| SEC-07 | Interface code that shows player text as HTML or lets the page pick events and commands |
| SEC-08, SEC-10 | Open HTTP handlers, secrets in client files |
| SEC-09 | Rewards, revives and messages without a cooldown, distance or state |
| SEC-12, SEC-13 | Other players' vehicles, stashes and records; checks that no longer hold after a wait |
| PERF-01 to PERF-08 | Loops with no wait or a short one, queries in loops, slow natives, oversized assets, too much data to every player, tables that only grow, natives that break with OAL |

The scan knows the entry points of ESX, QBCore, Qbox and ox. It follows what a client sends through all files of a
resource, but not into another resource. A **certain** finding counts in the score. A **suspicion** depends on the rest
of the server and does not count.

## Limits

A clean report does not prove that a server is safe. The last independent check used 18 public security fixes from
repositories the scan had never seen. The scan found 22 of 89 holes (25 %). Of 100 findings rated High or Critical, 36 were
wrong: 10 of 47 certain findings and 26 of 53 suspicions. The rules were then improved with these mistakes, so a new run on
the same code would not be independent.

The scan misses most mistakes in the game logic and most race conditions. It lists encrypted escrow files without reading
them.

## AI check (optional, off by default)

For a finding, the app can ask Google Gemini or Groq whether it is real, how an attacker would use it and what the smallest
fix is. You need your own API key. The app stores it in the Windows Credential Manager. A verdict never removes a finding and
never changes the score.

- **What is sent.** The app sends the functions on the way from the event to the finding, the rule and a safe example, never
  the whole project. It first replaces the secrets, webhooks, IPs and player identifiers it recognises. You see the exact
  text, the provider, the model and the cost before every check. The app never sends findings of SEC-04 (backdoors), SEC-06,
  SEC-10 (secrets) and PERF-06.
- **Terms.** Google allows API clients in the EEA, Switzerland and the UK only with a paid project, and may use the input of
  unpaid ones ([terms](https://aistudio.google.com/docs/terms)). Groq may log input for up to 30 days unless you turn on
  Zero Data Retention ([data controls](https://console.groq.com/settings/data-controls)).
- **Cost.** You set a limit per month. The app checks it before each request. It keeps answers, so you do not pay for the
  same question twice.
- **Fixes.** A fix must parse, remove the finding, add no new one, change at most 80 lines of one file, and call nothing
  dangerous or unknown. You see the difference and decide. The app keeps a backup outside the server folder, and you can
  undo the last fix until you close the app. Try fixes on a test server first.

On 2027-01-01, `gemini-3.5-flash-lite` judged 103 findings in public scripts whose answer was known. It confirmed 52 of 57
real holes and called 2 of them a false alarm. Of 46 harmless findings it recognised 18, left 13 open and wrongly confirmed
15. The answers were in German then. A finding cost about 0.4 cents and took 4 seconds. Groq and the larger Gemini model are not measured.

Models, prices and links are in `app/src-tauri/models.json`. A copy in `%APPDATA%\com.sysaqua.fivesecurity\` replaces it.

## Build

You need [Rust](https://rustup.rs) with the MSVC build tools, and Node.js.

```
cd app
npm ci
npm run tauri dev      # run
npm run tauri build    # installer
```

Run the tests with `cargo test -p engine` and, in `app`, `npm test`. [docs/tech](docs/tech) explains the structure in
German. `DECISIONS.md` and the Q numbers there refer to internal notes outside this repository.

## License

[GPL-3.0](LICENSE). The font [Saira](https://github.com/Omnibus-Type/Saira) is under the
[SIL Open Font License 1.1](app/public/fonts/OFL.txt).
