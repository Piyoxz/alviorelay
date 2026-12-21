use alvio_core::{AlvioResult, PeerId, RoomId, StreamLayer, TrackId};
use alvio_protocol::TrackInfo;

/// Hook interface connecting the signaling plane to an active SFU media engine.
pub trait MediaBridge: Send + Sync {
    /// Called after a peer joins a room.
    fn on_peer_joined(&self, _room_id: &RoomId, _peer_id: &PeerId) {}

    /// Called after a peer joins a room with display name and optional metadata.
    fn on_peer_joined_info(
        &self,
        room_id: &RoomId,
        peer_id: &PeerId,
        _peer_name: &str,
        _metadata: Option<&str>,
    ) {
        self.on_peer_joined(room_id, peer_id);
    }

    /// Called after a peer publishes a media track.
    fn on_track_published(&self, _room_id: &RoomId, _peer_id: &PeerId, _track: &TrackInfo) {}

    /// Called after a peer unpublishes a media track.
    fn on_track_unpublished(&self, _room_id: &RoomId, _peer_id: &PeerId, _track_id: &TrackId) {}

    /// Called when a peer subscribes to a track with an optional preferred simulcast layer.
    fn on_subscribe(
        &self,
        _room_id: &RoomId,
        _peer_id: &PeerId,
        _track_id: &TrackId,
        _preferred_layer: Option<StreamLayer>,
    ) {
    }

    /// Handles a client SDP offer.
    ///
    /// Returning `Ok(Some(answer_sdp))` sends a direct `RemoteAnswer` back to the peer.
    /// Returning `Ok(None)` falls back to broadcasting the offer to other room peers.
    fn on_offer(
        &self,
        _room_id: &RoomId,
        _peer_id: &PeerId,
        _sdp: &str,
    ) -> AlvioResult<Option<String>> {
        Ok(None)
    }

    /// Handles a trickle ICE candidate from a peer.
    ///
    /// Returning `true` indicates the media engine consumed the candidate and it should not
    /// be broadcast to other peers.
    fn on_ice_candidate(
        &self,
        _room_id: &RoomId,
        _peer_id: &PeerId,
        _candidate: &str,
        _sdp_mid: Option<&str>,
        _sdp_mline_index: Option<u32>,
    ) -> AlvioResult<bool> {
        Ok(false)
    }

    /// Called when a peer selects or changes desired simulcast layer for a track.
    fn on_layer_select(
        &self,
        _room_id: &RoomId,
        _peer_id: &PeerId,
        _track_id: &TrackId,
        _layer: StreamLayer,
    ) {
    }

    /// Called when a peer leaves a room or disconnects.
    fn on_peer_left(&self, _room_id: &RoomId, _peer_id: &PeerId) {}

    /// Called when a peer leaves a room or disconnects with a reason string.
    fn on_peer_left_reason(&self, room_id: &RoomId, peer_id: &PeerId, _reason: &str) {
        self.on_peer_left(room_id, peer_id);
    }
}
