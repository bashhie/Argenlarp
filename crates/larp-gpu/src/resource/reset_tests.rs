use super::commit_migrated_entries;
use std::sync::Arc;

#[test]
fn copy_failure_preserves_old_host_state_and_retires_nothing() {
    let old = Arc::new(10);
    let mut made = old.clone();
    let mut retired = Vec::new();
    let result = commit_migrated_entries(|| false, vec![(1, old.clone(), Arc::new(20), ())],
        |_, old, new, _| { made = new; retired.push(old); Some(4096) });
    assert_eq!(result, (0, 0, false));
    assert!(Arc::ptr_eq(&old, &made));
    assert!(retired.is_empty());
}

#[test]
fn successful_copy_revalidates_released_entries_before_publishing() {
    let old = Arc::new(10);
    let replacement = Arc::new(20);
    let mut made = old.clone();
    let mut retired = Vec::new();
    let staged = vec![(1, old.clone(), replacement.clone(), ()), (2, old.clone(), replacement.clone(), ())];
    let result = commit_migrated_entries(|| true, staged, |at, prior, new, _| {
        if at == 1 { return None; } // Resource::Drop removed the first entry.
        if !Arc::ptr_eq(&made, &prior) { return None; }
        made = new;
        retired.push(prior);
        Some(8192)
    });
    assert_eq!(result, (1, 8192, true));
    assert!(Arc::ptr_eq(&made, &replacement));
    assert_eq!(retired.len(), 1);
}
