use super::{finding, sec10};
use crate::cfg::{Command, last, nonzero, truthy};
use crate::{Finding, Resource, Severity};

const SECRETS: [&str; 6] =
    ["sv_licenseKey", "steam_webApiKey", "sv_tebexSecret", "rcon_password", "sv_prometheusBasicAuthPassword", "mysql_connection_string"];

const RCON_MIN: usize = 16;

pub fn check(commands: &[Command], resources: &[Resource], out: &mut Vec<Finding>) {
    let mut add = |severity: Severity, key: &str, at: Option<&Command>| out.push(finding("SEC-06", severity, key, at));

    for name in SECRETS {
        let public = commands.iter().find(|c| c.convar().is_some_and(|(n, _, public)| public && n.eq_ignore_ascii_case(name)));
        if let Some(c) = public
            && last(commands, name).is_some_and(|(_, v)| !v.is_empty())
        {
            add(Severity::Critical, "sec06.secret_public", Some(c));
        }
    }
    for c in commands {
        if let Some((name, value, true)) = c.convar()
            && !SECRETS.iter().any(|s| s.eq_ignore_ascii_case(name))
            && sec10::secret(value)
        {
            add(Severity::Critical, "sec06.secret_public", Some(c));
        }
    }
    // Not on docs.fivem.net; FXServer source: `true` skips the Cfx.re ticket, ESX then counts everyone as admin.
    if let Some((c, v)) = last(commands, "sv_lan")
        && truthy(v)
    {
        add(Severity::High, "sec06.sv_lan", Some(c));
    }
    // Without a connection string oxmysql connects as root.
    if started(commands, resources, "oxmysql") && last(commands, "mysql_connection_string").is_none() {
        add(Severity::Info, "sec06.db_no_connection", None);
    }
    // Unset or empty, RCON is off.
    if let Some((c, password)) = last(commands, "rcon_password")
        && !password.is_empty()
        && password.chars().count() < RCON_MIN
    {
        add(Severity::High, "sec06.rcon_weak", Some(c));
    }
    if let Some((c, conn)) = last(commands, "mysql_connection_string")
        && db_user(conn) == Some("root")
    {
        add(Severity::Medium, "sec06.db_root", Some(c));
    }
    if let Some((c, v)) = last(commands, "sv_scriptHookAllowed")
        && truthy(v)
    {
        add(Severity::High, "sec06.script_hook", Some(c));
    }
    if let Some((c, v)) = last(commands, "sv_enableNetworkedPhoneExplosions")
        && truthy(v)
    {
        add(Severity::Medium, "sec06.phone_explosions", Some(c));
    }
    // "Do not enable in production" (docs.fivem.net, Server Commands).
    if let Some((c, _)) = last(commands, "sv_devMode").filter(|(_, v)| truthy(v)) {
        add(Severity::High, "sec06.dev_mode", Some(c));
    }
    // Default true; "commonly used by malicious actors" (docs.fivem.net, Server Commands).
    let sounds = last(commands, "sv_enableNetworkedSounds");
    if sounds.is_none_or(|(_, v)| truthy(v)) {
        add(Severity::Info, "sec06.networked_sounds", sounds.map(|(c, _)| c));
    }
    // Every player is in `builtin.everyone`, and `command` is the console with all its commands (docs.fivem.net, ACE).
    let everyone = |c: &&Command| matches!(&c.args[..], [ace, who, what, how, ..] if ace.eq_ignore_ascii_case("add_ace") && who == "builtin.everyone" && what == "command" && how == "allow");
    if let Some(c) = commands.iter().find(everyone) {
        add(Severity::Critical, "sec06.everyone", Some(c));
    }
    // Lift the script sandbox; "only enable these for resources you trust completely" (docs.fivem.net, Sandbox).
    for c in commands {
        let severity = match c.args[0].to_ascii_lowercase().as_str() {
            "add_unsafe_child_process_permission" => Severity::Medium,
            "add_unsafe_worker_permission" | "add_filesystem_permission" => Severity::Low,
            _ => continue,
        };
        add(severity, "sec06.sandbox", Some(c));
    }
    // Default 0: clients may request control of any entity.
    let request = last(commands, "sv_filterRequestControl");
    if request.is_none_or(|(_, v)| !nonzero(v)) {
        add(Severity::Low, "sec06.request_control", request.map(|(c, _)| c));
    }
    // Empty, `/perf/` on the game port answers anyone.
    let perf = ["sv_prometheusBasicAuthUser", "sv_prometheusBasicAuthPassword"].map(|name| last(commands, name));
    if perf.iter().any(|set| set.is_none_or(|(_, v)| v.is_empty())) {
        add(Severity::Info, "sec06.perf_open", None);
    }
    let privacy = last(commands, "sv_endpointPrivacy");
    if privacy.is_none_or(|(_, v)| !truthy(v)) {
        add(Severity::Info, "sec06.endpoint_privacy", privacy.map(|(c, _)| c));
    }
}

fn started(commands: &[Command], resources: &[Resource], name: &str) -> bool {
    let Some(resource) = resources.iter().find(|r| r.name.eq_ignore_ascii_case(name)) else { return false };
    commands.iter().any(|c| match c.args.as_slice() {
        [cmd, target] if cmd.eq_ignore_ascii_case("ensure") || cmd.eq_ignore_ascii_case("start") => {
            target.eq_ignore_ascii_case(name)
                || (target.starts_with('[') && resource.dir.components().any(|p| p.as_os_str().to_string_lossy().eq_ignore_ascii_case(target)))
        }
        _ => false,
    })
}

/// The user oxmysql connects as (`src/config.ts`, 2026-10-06): from `mysql://user:pw@host/db`, else from
/// `key=value;…`, where `user`, `user id`, `username`, `uid` and the like name the user and the last one wins.
fn db_user(conn: &str) -> Option<&str> {
    if let Some((_, rest)) = conn.split_once("mysql://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        return authority.rsplit_once('@')?.0.split(':').next().filter(|u| !u.is_empty());
    }
    conn.split(';')
        .filter_map(|part| part.split_once('='))
        .filter(|(key, _)| user_key(key))
        .map(|(_, value)| value.split('=').next().unwrap_or_default())
        .next_back()
}

/// The keys oxmysql's `/(?:user\s?(?:id|name)?|uid)=/gi` turns into exactly `user`.
fn user_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key == "uid"
        || key.strip_prefix("user").is_some_and(|rest| matches!(rest.strip_prefix(char::is_whitespace).unwrap_or(rest), "" | "id" | "name"))
}

#[cfg(test)]
mod tests {
    use super::db_user;

    #[test]
    fn reads_the_db_user_like_oxmysql() {
        assert_eq!(db_user("mysql://root:pw@localhost:3306/es?charset=utf8mb4"), Some("root"));
        assert_eq!(db_user("mysql://root@localhost/es"), Some("root"));
        assert_eq!(db_user("mysql://fivem:p@ss@localhost/es"), Some("fivem"));
        assert_eq!(db_user("mysql://localhost/es"), None);
        assert_eq!(db_user("server=127.0.0.1;uid=root;password=;database=es"), Some("root"));
        assert_eq!(db_user("host=x;User Id=root;database=es"), Some("root"));
        assert_eq!(db_user("user=root;username=fivem"), Some("fivem"));
        assert_eq!(db_user("host=x;xuid=root"), None);
        // oxmysql does not trim: " user" is no user key.
        assert_eq!(db_user("host=x; user=root"), None);
    }
}
