use alvio_core::PeerId;
use alvio_sfu::{DataChannelMetadata, DataMessage, DataRouter};

#[test]
fn test_data_channel_room_routing_lifecycle() {
    let router = DataRouter::new();

    let alice = PeerId::from("alice-user");
    let bob = PeerId::from("bob-user");
    let charlie = PeerId::from("charlie-user");

    router.register_peer(alice.clone());
    router.register_peer(bob.clone());
    router.register_peer(charlie.clone());

    assert_eq!(router.active_peer_count(), 3);

    router.declare_channel(DataChannelMetadata::reliable("chat"));
    router.declare_channel(DataChannelMetadata::lossy("cursor", 0));
    router.declare_channel(DataChannelMetadata::reliable("whiteboard"));

    router.subscribe(&alice, "chat");
    router.subscribe(&alice, "whiteboard");

    router.subscribe(&bob, "chat");
    router.subscribe(&bob, "cursor");

    router.subscribe(&charlie, "chat");
    router.subscribe(&charlie, "cursor");
    router.subscribe(&charlie, "whiteboard");

    let chat_msg = DataMessage::text(alice.clone(), "chat", "Welcome to AlvioRelay Room!");
    let chat_recipients = router.route_broadcast(&chat_msg);

    assert_eq!(chat_recipients.len(), 2);
    assert!(chat_recipients.contains(&bob));
    assert!(chat_recipients.contains(&charlie));
    assert!(!chat_recipients.contains(&alice));

    let cursor_payload = vec![0x00, 0x64, 0x00, 0xC8];
    let cursor_msg = DataMessage::binary(bob.clone(), "cursor", cursor_payload);
    let cursor_recipients = router.route_broadcast(&cursor_msg);

    assert_eq!(cursor_recipients.len(), 1);
    assert_eq!(cursor_recipients[0], charlie);

    let wb_msg = DataMessage::text(alice.clone(), "whiteboard", "Drawing rect(10, 20, 100, 50)");
    assert!(router.route_direct(&wb_msg, &charlie));
    assert!(!router.route_direct(&wb_msg, &bob));

    router.unregister_peer(&bob);
    assert_eq!(router.active_peer_count(), 2);

    let chat_msg_2 = DataMessage::text(alice.clone(), "chat", "Bob has left.");
    let chat_recipients_2 = router.route_broadcast(&chat_msg_2);
    assert_eq!(chat_recipients_2, vec![charlie.clone()]);
}
