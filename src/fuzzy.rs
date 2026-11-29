//! Small fuzzy matcher used by the finder.

/// Case-insensitive subsequence match that rewards contiguous matches and
/// word-boundary hits, matching the behaviour of the TUI finder.
pub fn fuzzy_score(query: &str, target: &str) -> Option<i64> {
    let query: Vec<char> = query.to_lowercase().chars().collect();
    if query.is_empty() {
        return Some(0);
    }
    let target: Vec<char> = target.to_lowercase().chars().collect();

    let mut score = 0_i64;
    let mut index = 0_usize;
    let mut previous: Option<usize> = None;

    for wanted in query {
        let mut found = false;
        while index < target.len() {
            if target[index] != wanted {
                index += 1;
                continue;
            }
            score += 1;
            if previous.is_some_and(|previous| index == previous + 1) {
                score += 3;
            }
            if index == 0 || is_boundary(target[index - 1]) {
                score += 4;
            }
            previous = Some(index);
            index += 1;
            found = true;
            break;
        }
        if !found {
            return None;
        }
    }

    score -= target.len() as i64 / 8;
    Some(score)
}

fn is_boundary(value: char) -> bool {
    matches!(value, ' ' | '/' | '-' | '_' | '·' | '.' | '\t')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_subsequence() {
        assert!(fuzzy_score("gmar", "Gemma Maria").is_some());
        assert!(fuzzy_score("xyz", "Gemma Maria").is_none());
    }

    #[test]
    fn prefers_word_start() {
        let boundary = fuzzy_score("mar", "x maria").unwrap();
        let middle = fuzzy_score("mar", "xmaria").unwrap();
        assert!(boundary > middle);
    }

    #[test]
    fn empty_query_matches_everything() {
        assert_eq!(fuzzy_score("", "anything"), Some(0));
    }
}
