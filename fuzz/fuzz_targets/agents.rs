// SPDX-License-Identifier: AGPL-3.0-or-later
//! `User-Agent` and `Accept` headers from visitors, read for detailed
//! analytics: never a panic, a stored agent is short and has no control
//! characters, and classifying it again changes nothing.
#![no_main]

use hywarp_links::agent::{USER_AGENT_MAX, capped_user_agent, classify, is_browser};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let stored = capped_user_agent(text);
    assert!(stored.chars().count() <= USER_AGENT_MAX, "{stored:?}");
    assert!(!stored.chars().any(char::is_control), "{stored:?}");
    assert_eq!(capped_user_agent(&stored), stored);
    let agent = classify(text);
    assert_eq!(classify(&stored), agent);
    assert!(!agent.system.is_empty() && !agent.browser.is_empty());
    assert!(!agent.device.as_str().is_empty());
    let (user_agent, accept) = text.split_once('\n').unwrap_or((text, "text/html"));
    if is_browser(Some(user_agent), Some(accept)) {
        assert!(!hywarp_links::is_bot(user_agent), "{user_agent:?}");
    }
    assert!(!is_browser(None, Some(accept)));
    assert!(!is_browser(Some(user_agent), None));
});
