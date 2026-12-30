//! Bash completion from the command tree. Source the output in Bash.

use std::fmt::Write;

use crate::Manual;

fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

fn words(items: impl IntoIterator<Item = String>) -> String {
    items.into_iter().map(|s| quote(&s)).collect::<Vec<_>>().join(" ")
}

/// A Bash script that completes commands, aliases, flags and enumerated
/// flag values. Model strings enter the script only as quoted literals.
pub fn bash(manual: &Manual) -> String {
    let mut function = "_pod_manual".to_string();
    for byte in manual.name.bytes() {
        write!(function, "_{byte:02x}").unwrap();
    }
    let mut out = format!("{function}() {{\n");
    let Some(root) = manual.commands.iter().position(|c| c.path.is_empty()) else {
        return String::new();
    };
    writeln!(out, "    local node={root} i word pending='' cur=\"${{COMP_WORDS[COMP_CWORD]}}\"").unwrap();
    out.push_str("    local -a choices=()\n    COMPREPLY=()\n    for ((i=1; i<COMP_CWORD; i++)); do\n");
    out.push_str("        word=${COMP_WORDS[i]}\n        if [[ -n $pending ]]; then pending=''; continue; fi\n");
    out.push_str("        [[ $word == -- ]] && return 0\n        case \"$node:$word\" in\n");
    let mut choices = String::new();
    let mut values = String::new();
    for (node, cmd) in manual.commands.iter().enumerate() {
        let mut names = Vec::new();
        for child in manual.children(&cmd.path) {
            let target = manual.commands.iter().position(|c| c.path == child.path).unwrap();
            for name in child.path.last().into_iter().chain(&child.aliases) {
                writeln!(out, "            {}) node={target} ;;", quote(&format!("{node}:{name}"))).unwrap();
                names.push(name.clone());
            }
        }
        let mut pending = Vec::new();
        for flag in &cmd.flags {
            for spelling in flag.spellings() {
                if flag.value.is_some() {
                    let key = quote(&format!("{node}:{spelling}"));
                    pending.push(key.clone());
                    if !flag.values.is_empty() {
                        writeln!(values, "            {key}) choices=({}) ;;", words(flag.values.clone())).unwrap();
                    }
                }
                names.push(spelling);
            }
        }
        if !pending.is_empty() {
            writeln!(out, "            {}) pending=$word ;;", pending.join("|")).unwrap();
        }
        writeln!(choices, "            {node}) choices=({}) ;;", words(names)).unwrap();
    }
    out.push_str("        esac\n    done\n    if [[ -n $pending ]]; then\n        case \"$node:$pending\" in\n");
    out.push_str(&values);
    out.push_str("        esac\n    else\n        case $node in\n");
    out.push_str(&choices);
    out.push_str("        esac\n    fi\n    for word in \"${choices[@]}\"; do\n");
    out.push_str("        [[ $word == \"$cur\"* ]] && COMPREPLY+=(\"$word\")\n    done\n    return 0\n}\n");
    let names = std::iter::once(&manual.name).chain(&manual.names).cloned();
    writeln!(out, "complete -o default -F {function} -- {}", words(names)).unwrap();
    out
}
