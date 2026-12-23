use super::{AccountSignatureAssignment, SignatureId, SignatureSlot, Signatures, StoredSignature};

fn id(value: &str) -> SignatureId {
    SignatureId::new(value).expect("valid id")
}

fn signature(name: &str) -> StoredSignature {
    StoredSignature {
        name: name.to_owned(),
        body_html: format!("<p>{name}</p>"),
        body_plain: name.to_owned(),
    }
}

fn names(library: &Signatures) -> Vec<&str> {
    library
        .ordered()
        .iter()
        .map(|(_, entry)| entry.name.as_str())
        .collect()
}

#[test]
fn the_library_lists_in_the_order_signatures_were_added() {
    // Added in an order the id sort would not produce, so the list follows `order`, not the map.
    let mut library = Signatures::default();
    library.insert(id("zzz"), signature("Work"));
    library.insert(id("aaa"), signature("Personal"));
    library.insert(id("zzz"), signature("Work, renamed"));

    assert_eq!(names(&library), ["Work, renamed", "Personal"]);
}

#[test]
fn an_entry_missing_from_the_order_still_lists() {
    // A hand-edited (or half-written) store must never be able to hide a signature: an entry the
    // order forgot still shows, so the user can see and delete it.
    let mut library = Signatures::default();
    library.insert(id("one"), signature("One"));
    library.entries.insert(id("orphan"), signature("Orphan"));

    assert_eq!(names(&library), ["One", "Orphan"]);
}

#[test]
fn removing_a_signature_drops_it_from_the_order_too() {
    let mut library = Signatures::default();
    library.insert(id("one"), signature("One"));
    library.insert(id("two"), signature("Two"));

    assert!(library.remove(&id("one")));
    assert!(!library.remove(&id("one")));
    assert_eq!(library.order, vec![id("two")]);
}

#[test]
fn a_slot_resolves_to_its_signature_and_a_stale_or_empty_one_to_none() {
    let mut library = Signatures::default();
    library.insert(id("work"), signature("Work"));
    let assignment = AccountSignatureAssignment {
        new_message: Some(id("work")),
        reply_forward: Some(id("deleted")),
    };

    let (resolved, body) = library
        .assigned(&assignment, SignatureSlot::NewMessage)
        .expect("the new-message slot names a signature in the library");
    assert_eq!(resolved, &id("work"));
    assert_eq!(body.name, "Work");
    assert!(
        library
            .assigned(&assignment, SignatureSlot::ReplyForward)
            .is_none()
    );
    assert!(
        library
            .assigned(
                &AccountSignatureAssignment::default(),
                SignatureSlot::NewMessage
            )
            .is_none()
    );
}

#[test]
fn only_a_signature_in_the_library_can_be_assigned() {
    let mut library = Signatures::default();
    library.insert(id("work"), signature("Work"));

    assert_eq!(library.assignable(Some(id("work"))), Some(id("work")));
    assert_eq!(library.assignable(Some(id("deleted"))), None);
    assert_eq!(library.assignable(None), None);
}

#[test]
fn a_signature_body_never_reaches_its_debug_output() {
    // The privacy rule made checkable: a signature carries a name, a phone number, a logo. `{:?}`
    // is what a stray log line reaches for, so it must print lengths only.
    let rendered = format!("{:?}", signature("Work"));
    assert!(!rendered.contains("Work"));
    assert!(rendered.contains("body_html_len"));
}

#[test]
fn an_assignment_addresses_its_two_slots_independently() {
    let mut assignment = AccountSignatureAssignment::default();
    assert!(assignment.is_empty());

    assignment.set_slot(SignatureSlot::NewMessage, Some(id("one")));
    assert_eq!(assignment.slot(SignatureSlot::NewMessage), Some(&id("one")));
    assert_eq!(assignment.slot(SignatureSlot::ReplyForward), None);
    assert!(!assignment.is_empty());

    assignment.set_slot(SignatureSlot::NewMessage, None);
    assert!(assignment.is_empty());
}

#[test]
fn a_blank_or_control_bearing_id_is_refused() {
    // A store can be edited by hand; a control character in a key would break the file it is
    // written back into, so it is refused at the boundary rather than round-tripped.
    assert!(SignatureId::new("  ").is_none());
    assert!(SignatureId::new("a\nb").is_none());
    assert!(SignatureId::new("kK3-x_9").is_some());
}

/// What a host stores: the ids bare, an empty slot and an absent `body_plain` read back as their
/// defaults, so a store written before a field existed still reads.
#[cfg(feature = "serde")]
#[test]
fn the_library_and_an_assignment_read_back_as_they_were_stored() {
    let mut library = Signatures::default();
    library.insert(id("work"), signature("Work"));
    let stored = serde_json::to_value(&library).unwrap();
    assert_eq!(stored["order"], serde_json::json!(["work"]));
    assert_eq!(
        serde_json::from_value::<Signatures>(stored).unwrap(),
        library
    );

    let read: Signatures = serde_json::from_value(serde_json::json!({
        "entries": { "work": { "name": "Work", "body_html": "<p>Work</p>" } }
    }))
    .unwrap();
    assert_eq!(read.get(&id("work")).unwrap().body_plain, "");
    assert_eq!(read.order, Vec::<SignatureId>::new());

    let assignment: AccountSignatureAssignment =
        serde_json::from_value(serde_json::json!({ "new_message": "work" })).unwrap();
    assert_eq!(
        assignment.slot(SignatureSlot::NewMessage),
        Some(&id("work"))
    );
    assert_eq!(assignment.slot(SignatureSlot::ReplyForward), None);
}
