//! The settings: which files there are, what each one says, and what counts in the end.

use crate::clean;
use crate::known::{self, Counts};
use crate::places::{Origin, Places, Reader};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A place where settings can be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    /// Whose they are.
    pub from: Origin,
    /// The file.
    pub file: String,
    /// Whether it counts.
    pub state: State,
    /// How many keys it has.
    pub keys: usize,
}

/// Whether a file with settings counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum State {
    /// It does.
    Used,
    /// There is none.
    Missing,
    /// It is not what it should, so Claude Code leaves it out, or does not start if it is a managed one.
    Broken(String),
    /// It is there and does not count, for this reason.
    Ignored(String),
}

/// A key of the settings, with what counts and with what everybody said.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Setting {
    /// Its name with points, such as `permissions.allow`.
    pub key: String,
    /// What counts. Nothing if whoever says it may not.
    pub value: Option<Value>,
    /// Who said it. Several, if what they say is put together.
    pub from: Vec<Origin>,
    /// Why this one.
    pub why: String,
    /// Whether the documentation that we have names it.
    pub known: bool,
    /// Whether the documentation says that it changes speed, context or cost.
    pub performance: bool,
    /// What else there is to say about it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// What others said, and does not count.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub others: Vec<Said>,
}

/// What somebody said, and does not count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Said {
    /// Who.
    pub from: Origin,
    /// What.
    pub value: Value,
    /// Why it does not count.
    pub why: String,
}

/// One document with settings, whole. It stays inside of this program.
struct Document {
    from: Origin,
    file: String,
    value: Value,
}

/// All the settings of one session, as they are. Nothing of this is shown without going through [`Settings::shown`].
pub(crate) struct Settings {
    documents: Vec<Document>,
    pub sources: Vec<Source>,
    environment: BTreeMap<String, String>,
}

/// What counts for a key, as it is.
pub(crate) struct Answer {
    pub value: Value,
    pub from: Vec<Origin>,
    why: &'static str,
    others: Vec<(Origin, Value, String)>,
}

/// What a file says: nothing if there is none, and why if it cannot be used.
type Read = Result<Option<Value>, String>;

/// Keys whose value is taken whole from the highest one, although it is a list or has things inside.
const WHOLE: [&str; 5] = ["fallbackModel", "modelPicker", "statusLine", "fileSuggestion", "modelOverrides"];

/// Keys where the strictest one counts, whoever says it: the key, what is strict, and who can say it.
const STRICT: [(&str, bool, &[Origin]); 13] = {
    const ANY: &[Origin] = &[];
    const HIGH: &[Origin] = &[Origin::User, Origin::CommandLine];
    [
        ("disableClaudeAiConnectors", true, ANY),
        ("disableRemoteControl", true, ANY),
        ("enableArtifact", false, ANY),
        ("disableArtifact", true, ANY),
        ("isolatePeerMachines", true, ANY),
        ("permissions.blockReadsOutsideWorkingDirectories", true, ANY),
        ("permissions.blockWritesOutsideWorkingDirectories", true, ANY),
        ("permissions.denyInsteadOfPrompting", true, HIGH),
        ("autoMode.classifyAllShell", true, HIGH),
        ("remoteControlAtStartup", false, &[Origin::Project, Origin::Local]),
        ("useAutoModeDuringPlan", false, ANY),
        ("syncClaudeAiSkills", false, ANY),
        ("syncClaudeAiPlugins", false, ANY),
    ]
};

impl Settings {
    /// Reads all of them.
    pub fn read(reader: &mut Reader<'_>) -> Self {
        let places = reader.places;
        let mut all = Self { documents: Vec::new(), sources: Vec::new(), environment: places.environment.clone() };
        all.managed(reader);
        if let Some(said) = &places.said {
            let (file, value) = if said.trim_start().starts_with('{') {
                let value = serde_json::from_str(said).map(Some);
                ("--settings".to_owned(), value.map_err(|_| "what --settings says is not JSON".to_owned()))
            } else {
                let path = PathBuf::from(said);
                let value = reader.json(&path);
                (places.show(&path), value)
            };
            all.add(Origin::CommandLine, file, value);
        }
        for (from, path) in [
            (Origin::Local, places.local_settings()),
            (Origin::Project, places.project.join(".claude/settings.json")),
            (Origin::User, places.config.join("settings.json")),
        ] {
            // A session that starts in the home has one file for both, and it is the one of the user.
            let twice = from == Origin::Project && path == places.config.join("settings.json");
            let value = if twice { Ok(None) } else { reader.json(&path) };
            all.add(from, places.show(&path), value);
        }
        all
    }

    fn add(&mut self, from: Origin, file: String, value: Read) {
        let (state, keys) = match value {
            Ok(None) => (State::Missing, 0),
            Ok(Some(value)) => match value.as_object().map(serde_json::Map::len) {
                Some(keys) => {
                    self.documents.push(Document { from: from.clone(), file: file.clone(), value });
                    (State::Used, keys)
                }
                None => (State::Broken("it is JSON, but not an object".to_owned()), 0),
            },
            Err(problem) => (State::Broken(problem), 0),
        };
        self.sources.push(Source { from, file, state, keys });
    }

    /// What an organisation says: from its server, from a profile, and from files. Usually only the first one counts.
    fn managed(&mut self, reader: &mut Reader<'_>) {
        let places = reader.places;
        let remote = places.config.join("remote-settings.json");
        let mut ranks: Vec<Vec<(PathBuf, Read)>> = vec![vec![(remote.clone(), reader.json(&remote))]];
        for path in &places.preferences {
            let value = property_list(path, places, reader);
            ranks.push(vec![(path.clone(), value)]);
        }
        // The last of the small files wins over the ones before, and all of them over the large one.
        let mut files: Vec<_> = reader
            .list(&places.managed.join("managed-settings.d"))
            .into_iter()
            .filter(|path| path.extension().is_some_and(|ending| ending == "json"))
            .filter(|path| !path.file_name().unwrap_or_default().to_string_lossy().starts_with('.'))
            .collect();
        files.reverse();
        files.push(places.managed.join("managed-settings.json"));
        ranks.push(files.into_iter().map(|path| (path.clone(), reader.json(&path))).collect());

        let says = |value: &Value| {
            let policy = |key: &String| !["wslInheritsWindowsSettings", "managedSourcesBehavior"].contains(&&**key);
            value.as_object().is_some_and(|keys| keys.keys().any(policy))
        };
        let together = ranks.iter().flatten().filter_map(|(_, value)| value.as_ref().ok()?.as_ref());
        let merge =
            together.filter_map(|value| value.get("managedSourcesBehavior")).next().is_some_and(|how| how == "merge");
        let mut decided = false;
        for rank in ranks {
            let has = rank.iter().any(|(_, value)| matches!(value, Ok(Some(value)) if says(value)));
            for (path, value) in rank {
                let file = places.show(&path);
                match value {
                    Ok(Some(value)) if decided && !merge => self.sources.push(Source {
                        from: Origin::Managed,
                        file,
                        state: State::Ignored("only the first source of an organisation counts".to_owned()),
                        keys: value.as_object().map_or(0, serde_json::Map::len),
                    }),
                    value => self.add(Origin::Managed, file, value),
                }
            }
            decided |= has;
        }
    }

    /// What counts for a key.
    pub fn answer(&self, path: &[&str]) -> Option<Answer> {
        let owned: Vec<String> = path.iter().map(|&one| one.to_owned()).collect();
        self.resolve(&owned)
    }

    /// Its value, if it is one word or several.
    pub fn value(&self, path: &[&str]) -> Option<Value> {
        self.answer(path).map(|answer| answer.value)
    }

    /// Whether it says yes. Nothing if nobody says anything.
    pub fn flag(&self, path: &[&str]) -> Option<bool> {
        self.value(path)?.as_bool()
    }

    /// Its text, if it is one that is not empty.
    pub fn text(&self, path: &[&str]) -> Option<String> {
        self.value(path)?.as_str().filter(|text| !text.is_empty()).map(str::to_owned)
    }

    /// The texts of a list.
    pub fn texts(&self, path: &[&str]) -> Vec<String> {
        let all = self.value(path).and_then(|value| value.as_array().cloned()).unwrap_or_default();
        all.iter().filter_map(|one| one.as_str().map(str::to_owned)).collect()
    }

    /// What each document says of a key, from the highest one.
    pub fn each(&self, path: &[&str]) -> Vec<(Origin, Value)> {
        let one = |document: &Document| {
            let value = path.iter().try_fold(&document.value, |value, name| value.get(name))?;
            Some((document.from.clone(), value.clone()))
        };
        self.documents.iter().filter_map(one).collect()
    }

    /// The hooks of each document, from the highest one, with its file.
    pub fn hooks(&self) -> Vec<(Origin, String, Value)> {
        let one = |document: &Document| {
            Some((document.from.clone(), document.file.clone(), document.value.get("hooks")?.clone()))
        };
        self.documents.iter().filter_map(one).collect()
    }

    /// A variable, as the session would have it: what the settings say, and if not what it starts with. That the settings
    /// win over the shell is what we have seen, and not something that the documentation says.
    pub fn variable(&self, name: &str) -> Option<(String, Origin)> {
        if let Some(answer) = self.answer(&["env", name]) {
            let text = answer.value.as_str().map_or_else(|| answer.value.to_string(), str::to_owned);
            return Some((text, answer.from.into_iter().next()?));
        }
        self.environment.get(name).map(|value| (value.clone(), Origin::Environment))
    }

    /// Whether a variable is there and is not a way to say no.
    pub fn switched(&self, name: &str) -> bool {
        self.variable(name).is_some_and(|(value, _)| !["", "0", "false", "no", "off"].contains(&&*value.to_lowercase()))
    }

    fn resolve(&self, path: &[String]) -> Option<Answer> {
        let name = path.join(".");
        let key = known::find(path);
        let mut others = Vec::new();
        let mut said: Vec<(Origin, Value)> = Vec::new();
        for document in &self.documents {
            let Some(value) = path.iter().try_fold(&document.value, |value, name| value.get(name)) else { continue };
            match why_not(&name, path, key, &document.from, value) {
                Some(why) => others.push((document.from.clone(), value.clone(), why)),
                None => said.push((document.from.clone(), value.clone())),
            }
        }
        let first = said.first()?.clone();
        let lower = |others: &mut Vec<_>, rest: Vec<(Origin, Value)>, why: &str| {
            others.extend(rest.into_iter().map(|(from, value)| (from, value, why.to_owned())));
        };

        if let Some((_, strict, who)) = STRICT.iter().find(|(strict, ..)| *strict == name)
            && first.1 != *strict
            && let Some(at) =
                said.iter().position(|(from, value)| *value == *strict && (who.is_empty() || who.contains(from)))
        {
            let (from, value) = said.remove(at);
            lower(&mut others, said, "somebody below is stricter");
            return Some(Answer { value, from: vec![from], why: "the strictest one counts", others });
        }
        if name == "maxEffortLevel" {
            let rank = |value: &Value| effort_rank(value.as_str().unwrap_or_default()).unwrap_or(usize::MAX);
            let at = (0..said.len()).min_by_key(|&at| rank(&said[at].1))?;
            let (from, value) = said.remove(at);
            lower(&mut others, said, "somebody asks for less");
            return Some(Answer { value, from: vec![from], why: "the lowest one counts", others });
        }
        let managed_list = name == "availableModels" && first.0 == Origin::Managed;
        if first.1.is_array() && !WHOLE.contains(&name.as_str()) && !managed_list {
            let mut all: Vec<Value> = Vec::new();
            let mut from: Vec<Origin> = Vec::new();
            for (origin, value) in said {
                let Value::Array(items) = value else {
                    others.push((origin, value, "it is not a list, and the one above is".to_owned()));
                    continue;
                };
                all.extend(items);
                if !from.contains(&origin) {
                    from.push(origin);
                }
            }
            let mut seen = BTreeSet::new();
            all.retain(|one| seen.insert(one.to_string()));
            let why = if from.len() > 1 { "the lists of all are put together" } else { "nobody else says it" };
            return Some(Answer { value: all.into(), from, why, others });
        }
        let alone = said.len() == 1;
        lower(&mut others, said.split_off(1), "somebody above says it too");
        let why = if alone { "nobody else says it" } else { "the highest one counts" };
        Some(Answer { value: first.1, from: vec![first.0], why, others })
    }

    /// All the keys that anybody says, without secrets. The hooks and the servers have lists of their own.
    pub fn shown(&self) -> Vec<Setting> {
        let mut paths = BTreeSet::new();
        for document in &self.documents {
            leaves(&document.value, &mut Vec::new(), &mut paths);
        }
        paths.iter().map(|path| self.show(path)).collect()
    }

    fn show(&self, path: &[String]) -> Setting {
        let key = known::find(path);
        let holder = path.iter().find(|name| clean::hides(name)).cloned();
        let show = |value: &Value| {
            let name = holder.as_deref().unwrap_or_else(|| path.last().map_or("", String::as_str));
            clean::value(name, value, key.is_some())
        };
        let mut notes: Vec<String> =
            key.map(|key| key.note).filter(|note| !note.is_empty()).map(str::to_owned).into_iter().collect();
        let name = path.join(".");
        if name == "crossSessionInbound" {
            notes.push("the strictest one counts, and the documentation that we have does not order them".to_owned());
        }
        if key.is_none() {
            notes.push("the documentation of 2.1.358 that we have does not name it".to_owned());
        }
        let answer = self.resolve(path);
        let refused = || {
            let wrong = |document: &Document| {
                let value = path.iter().try_fold(&document.value, |value, name| value.get(name))?;
                let why = why_not(&name, path, key, &document.from, value)?;
                Some((document.from.clone(), value.clone(), why))
            };
            self.documents.iter().filter_map(wrong).collect::<Vec<_>>()
        };
        let (value, from, why, others) = match answer {
            Some(answer) => (Some(show(&answer.value)), answer.from, answer.why, answer.others),
            None => (None, Vec::new(), "nobody who may say it says it", refused()),
        };
        let others = others.into_iter().map(|(from, value, why)| Said { from, value: show(&value), why }).collect();
        Setting {
            key: clean::text(&name),
            value,
            from,
            why: why.to_owned(),
            known: key.is_some(),
            performance: key.is_some_and(|key| key.performance),
            notes,
            others,
        }
    }
}

/// Why what this one says does not count. Nothing if it does.
fn why_not(
    name: &str,
    path: &[String],
    key: Option<&'static known::Key>,
    from: &Origin,
    value: &Value,
) -> Option<String> {
    let key = key?;
    let refused = match key.counts {
        Counts::Anywhere => None,
        Counts::NotProject => (*from == Origin::Project).then_some("it does not count in what a project shares"),
        Counts::UserOrManaged => matches!(from, Origin::Project | Origin::Local)
            .then_some("it only counts in the settings of the user or of an organisation"),
        Counts::Managed => (*from != Origin::Managed).then_some("it only counts in what an organisation manages"),
        Counts::Global => Some("it only counts in ~/.claude.json"),
    };
    if let Some(refused) = refused {
        return Some(refused.to_owned());
    }
    if name == "permissions.defaultMode"
        && matches!(from, Origin::Project | Origin::Local)
        && matches!(value.as_str(), Some("auto" | "bypassPermissions"))
    {
        return Some("a project cannot ask for this mode".to_owned());
    }
    let held = path.first().is_some_and(|first| first == "env");
    if held && name == "env.CLAUDE_CONFIG_DIR" && matches!(from, Origin::Project | Origin::Local) {
        return Some("a project cannot move the configuration of the user".to_owned());
    }
    if held && name == "env.CLAUDE_CODE_OAUTH_TOKEN" && matches!(from, Origin::Project | Origin::Local) {
        return Some("a project cannot bring a login".to_owned());
    }
    if name == "prependPlugins" && *from == Origin::CommandLine {
        return Some("it does not count on the command line".to_owned());
    }
    let listed = path.len() == key.name.split('.').count() && !key.values.is_empty();
    if listed && !value.as_str().is_some_and(|value| key.values.contains(&value)) {
        return Some(format!("it is none of {}, so Claude Code rejects it, or the whole file", key.values.join(", ")));
    }
    None
}

/// The order of the efforts.
pub(crate) fn effort_rank(effort: &str) -> Option<usize> {
    ["low", "medium", "high", "xhigh", "max"].iter().position(|one| *one == effort)
}

/// Every key that has a value and not more keys inside.
fn leaves(value: &Value, path: &mut Vec<String>, all: &mut BTreeSet<Vec<String>>) {
    let whole = path.len() == 1 && WHOLE.contains(&path[0].as_str());
    match value.as_object().filter(|fields| !fields.is_empty() && !whole && path.len() < 8) {
        Some(fields) => {
            for (name, value) in fields {
                if path.is_empty() && ["hooks", "managedMcpServers"].contains(&name.as_str()) {
                    continue;
                }
                path.push(name.clone());
                leaves(value, path, all);
                path.pop();
            }
        }
        None if path.is_empty() => {}
        None => {
            all.insert(path.clone());
        }
    }
}

/// The preferences that a profile leaves are a property list, and the system knows how to say it in JSON.
fn property_list(path: &Path, places: &Places, reader: &mut Reader<'_>) -> Read {
    if reader.bytes(path, 4 << 20).is_none() {
        return Ok(None);
    }
    let file = path.to_string_lossy();
    let arguments = ["-convert", "json", "-o", "-", &file];
    let said = crate::ask::ask(Path::new("/usr/bin/plutil"), &arguments, places);
    let value = said.and_then(|said| serde_json::from_slice(&said).map_err(|_| "it is not a property list".to_owned()));
    if let Err(problem) = &value {
        reader.problem(path, problem.clone());
    }
    value.map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn settings(documents: &[(Origin, Value)]) -> Settings {
        let documents = documents.iter().map(|(from, value)| Document {
            from: from.clone(),
            file: String::new(),
            value: value.clone(),
        });
        Settings { documents: documents.collect(), sources: Vec::new(), environment: BTreeMap::new() }
    }

    #[test]
    fn the_highest_one_counts_and_lists_are_put_together() {
        let all = settings(&[
            (Origin::Local, json!({"model": "claude-opus-5-6", "permissions": {"allow": ["Read", "Bash(ls *)"]}})),
            (
                Origin::User,
                json!({"model": "claude-haiku-5-5", "permissions": {"allow": ["Read", "WebFetch"]}, "fallbackModel": ["a"]}),
            ),
        ]);
        let shown = all.shown();
        let find = |key: &str| shown.iter().find(|one| one.key == key).unwrap();
        let model = find("model");
        assert_eq!((model.value.clone(), &model.from), (Some(json!("claude-opus-5-6")), &vec![Origin::Local]));
        assert_eq!(model.others[0].from, Origin::User);
        let allow = find("permissions.allow");
        assert_eq!(allow.value, Some(json!(["Read", "Bash(ls *)", "WebFetch"])));
        assert_eq!(allow.from, [Origin::Local, Origin::User]);
        assert_eq!(find("fallbackModel").from, [Origin::User]);
    }

    #[test]
    fn some_keys_have_rules_of_their_own() {
        let all = settings(&[
            (Origin::Managed, json!({"disableRemoteControl": false, "maxEffortLevel": "high"})),
            (Origin::Local, json!({"permissions": {"defaultMode": "bypassPermissions"}, "effortLevel": "max"})),
            (Origin::Project, json!({"deniedModels": ["x"], "autoMode": {"rules": 1}, "copyOnSelect": true})),
            (
                Origin::User,
                json!({
                    "disableRemoteControl": true, "maxEffortLevel": "low", "effortLevel": "medium",
                    "permissions": {"defaultMode": "plan"},
                }),
            ),
        ]);
        assert_eq!(all.value(&["disableRemoteControl"]), Some(json!(true)));
        assert_eq!(all.value(&["maxEffortLevel"]), Some(json!("low")));
        assert_eq!(all.value(&["permissions", "defaultMode"]), Some(json!("plan")));
        // `max` cannot be written in a file.
        assert_eq!(all.value(&["effortLevel"]), Some(json!("medium")));
        assert!(all.value(&["deniedModels"]).is_none());
        let shown = all.shown();
        let denied = shown.iter().find(|one| one.key == "deniedModels").unwrap();
        assert_eq!(denied.value, None);
        assert!(denied.others[0].why.contains("organisation"));
        assert_eq!(shown.iter().find(|one| one.key == "copyOnSelect").unwrap().value, None);
    }

    #[test]
    fn what_nobody_knows_is_listed_without_saying_what_it_is() {
        let all = settings(&[(Origin::User, json!({"tomorrow": {"deep": "plain"}, "env": {"A": "plain", "B": ""}}))]);
        let shown = all.shown();
        assert!(!serde_json::to_string(&shown).unwrap().contains("plain"));
        let deep = shown.iter().find(|one| one.key == "tomorrow.deep").unwrap();
        assert!(!deep.known && deep.notes[0].contains("does not name it"));
        assert_eq!(shown.iter().find(|one| one.key == "env.B").unwrap().value, Some(json!(clean::EMPTY)));
        assert_eq!(all.variable("A"), Some(("plain".to_owned(), Origin::User)));
        assert!(all.switched("A") && !all.switched("B") && !all.switched("C"));
    }
}
