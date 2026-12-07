//! What a Read does when the app in front can't be read through AT-SPI: tell the user.
//!
//! Berang reads neither the clipboard nor the highlighted text then. Both outlive what the user was looking at,
//! so a Read would speak something they didn't ask for.

/// Why the app's accessibility tree could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The app doesn't expose a tree. It needs a restart once accessibility is on.
    NoTree,
    Other,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Notice {
    pub summary: String,
    pub body: String,
}

pub fn notice(why: Why, app: &str) -> Notice {
    match why {
        Why::NoTree => Notice {
            summary: format!("Berang can't read {app} yet"),
            body: format!(
                "Quit and reopen {app}, then press Read again. Chrome-based apps need a setting turned on \
                 first: see \"Chrome and Electron apps on Linux\" in Berang's README."
            ),
        },
        Why::Other => Notice {
            summary: format!("Berang couldn't read {app}"),
            body: format!("Press Read again. If it keeps happening, restart {app} once."),
        },
    }
}

/// A window class such as `com.t3tools.T3Code` or `google-chrome`, as a name a person would use.
pub fn app_name(class: &str) -> String {
    match class.rsplit('.').next().filter(|name| !name.is_empty()) {
        Some(name) => name.to_owned(),
        None => "that app".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_without_a_tree_is_named_and_told_to_restart_and_where_the_steps_are() {
        let Notice { summary, body } = notice(Why::NoTree, "T3Code");
        assert!(summary.contains("T3Code"));
        assert!(body.contains("Quit and reopen T3Code"));
        assert!(body.contains("Chrome-based apps"));
        assert!(body.contains("Chrome and Electron apps on Linux"));
    }

    #[test]
    fn any_other_failure_names_the_app_too() {
        let Notice { summary, body } = notice(Why::Other, "chrome");
        assert!(summary.contains("chrome"));
        assert!(body.contains("Press Read again"));
    }

    #[test]
    fn app_names_drop_the_reverse_domain() {
        assert_eq!(app_name("com.t3tools.T3Code"), "T3Code");
        assert_eq!(app_name("google-chrome"), "google-chrome");
        assert_eq!(app_name(""), "that app");
    }
}
