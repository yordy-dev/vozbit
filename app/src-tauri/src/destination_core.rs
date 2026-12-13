//! Choosing a text destination is an explicit user action, independent of foreground focus.
#[derive(Debug, Clone)]
pub(crate) struct Destination<T> {
    value: Option<T>,
    chosen_at: u64,
    frozen: bool,
}
impl<T: Clone> Default for Destination<T> {
    fn default() -> Self { Self { value: None, chosen_at: 0, frozen: false } }
}
impl<T: Clone> Destination<T> {
    pub fn choose(&mut self, value: T, at: u64) -> bool {
        self.update(Some(value),at)
    }
    pub fn clear(&mut self,at:u64)->bool{self.update(None,at)}
    fn update(&mut self,value:Option<T>,at:u64)->bool{
        if self.frozen || at < self.chosen_at { return false; }
        self.value = value;
        self.chosen_at = at;
        true
    }
    pub fn current(&self) -> Option<T> { self.value.clone() }
    pub fn freeze(&mut self) -> Option<T> { self.frozen = true; self.current() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_protected_field_clears_the_old_destination_and_rejects_delayed_choices(){
        let mut target=Destination::default();target.choose("chat",100);
        assert!(target.clear(200));assert_eq!(target.current(),None);
        assert!(!target.choose("old chat",150));assert_eq!(target.current(),None);
        assert!(target.choose("new chat",300));assert_eq!(target.current(),Some("new chat"));
    }
    #[test]
    fn the_first_choice_is_valid_at_the_clock_origin(){let mut destination=Destination::default();assert!(destination.choose("A",0));assert_eq!(destination.current(),Some("A"));}
    #[test]
    fn equal_timestamps_preserve_the_latest_explicit_choice(){let mut destination=Destination::default();destination.choose("A",100);assert!(destination.choose("B",100));assert_eq!(destination.current(),Some("B"));}
    #[test]
    fn navigation_alone_keeps_the_chosen_field() {
        let mut destination = Destination::default();
        destination.choose("chat A", 100);
        assert_eq!(destination.current(), Some("chat A"));
        assert_eq!(destination.freeze(), Some("chat A"));
    }
    #[test]
    fn an_explicit_new_choice_replaces_the_destination() {
        let mut destination = Destination::default();
        assert!(destination.choose("chat A", 100));
        assert!(destination.choose("chat B", 200));
        assert_eq!(destination.current(), Some("chat B"));
    }
    #[test]
    fn delayed_old_browser_events_cannot_replace_a_newer_choice() {
        let mut destination = Destination::default();
        destination.choose("Word", 200);
        assert!(!destination.choose("old browser field", 150));
        assert_eq!(destination.current(), Some("Word"));
    }
    #[test]
    fn delivery_freezes_one_destination_and_never_guesses_another() {
        let mut destination = Destination::default();
        destination.choose("chat A", 100);
        assert_eq!(destination.freeze(), Some("chat A"));
        assert!(!destination.choose("chat B", 200));
        assert_eq!(destination.current(), Some("chat A"));
    }
}
