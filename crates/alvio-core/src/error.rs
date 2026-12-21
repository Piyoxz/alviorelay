//! Structured error types and API error envelopes for AlvioRelay.

use crate::types::{PeerId, RoomId, TrackId};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Convenience result alias using [`AlvioError`].
pub type AlvioResult<T> = Result<T, AlvioError>;

/// Domain error type shared across AlvioRelay crates and services.
#[derive(Error, Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum AlvioError {
    /// Configuration loading, parsing, or validation error.
    #[error("Configuration error: {0}")]
    Config(String),

    /// Input validation error (for example, an invalid identifier or enum value).
    #[error("Validation error: {0}")]
    Validation(String),

    /// Referenced room does not exist.
    #[error("Room '{0}' not found")]
    RoomNotFound(RoomId),

    /// Room has reached its configured maximum peer capacity.
    #[error("Room '{0}' has reached maximum peer capacity")]
    RoomFull(RoomId),

    /// Referenced peer does not exist.
    #[error("Peer '{0}' not found")]
    PeerNotFound(PeerId),

    /// Referenced media track does not exist.
    #[error("Track '{0}' not found")]
    TrackNotFound(TrackId),

    /// Authentication failed (missing, expired, or invalid credentials).
    #[error("Authentication failed: {0}")]
    Authentication(String),

    /// Authenticated caller is not permitted to perform the requested action.
    #[error("Authorization forbidden: {0}")]
    Authorization(String),

    /// Signaling protocol violation or malformed signaling message.
    #[error("Signaling protocol violation: {0}")]
    Signaling(String),

    /// WebRTC / ICE / DTLS transport failure.
    #[error("WebRTC transport error: {0}")]
    Transport(String),

    /// Media routing or SFU pipeline error.
    #[error("Media routing error: {0}")]
    Media(String),

    /// Recording or object storage backend failure.
    #[error("Storage backend error: {0}")]
    Storage(String),

    /// Unexpected internal server error.
    #[error("Internal server error: {0}")]
    Internal(String),
}

impl AlvioError {
    /// Returns a stable, language-agnostic machine-readable error code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Config(_) => "CONFIG_ERROR",
            Self::Validation(_) => "VALIDATION_ERROR",
            Self::RoomNotFound(_) => "ROOM_NOT_FOUND",
            Self::RoomFull(_) => "ROOM_FULL",
            Self::PeerNotFound(_) => "PEER_NOT_FOUND",
            Self::TrackNotFound(_) => "TRACK_NOT_FOUND",
            Self::Authentication(_) => "AUTHENTICATION_FAILED",
            Self::Authorization(_) => "AUTHORIZATION_FORBIDDEN",
            Self::Signaling(_) => "SIGNALING_ERROR",
            Self::Transport(_) => "TRANSPORT_ERROR",
            Self::Media(_) => "MEDIA_ROUTING_ERROR",
            Self::Storage(_) => "STORAGE_ERROR",
            Self::Internal(_) => "INTERNAL_ERROR",
        }
    }

    /// Returns the conventional HTTP status code for this error variant.
    pub const fn http_status_code(&self) -> u16 {
        match self {
            Self::Validation(_) | Self::Signaling(_) => 400,
            Self::Authentication(_) => 401,
            Self::Authorization(_) => 403,
            Self::RoomNotFound(_) | Self::PeerNotFound(_) | Self::TrackNotFound(_) => 404,
            Self::RoomFull(_) => 409,
            Self::Transport(_) => 502,
            Self::Storage(_) => 503,
            Self::Config(_) | Self::Media(_) | Self::Internal(_) => 500,
        }
    }

    /// Returns `true` when the failing operation is generally safe to retry.
    pub const fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::Transport(_) | Self::Storage(_) | Self::Internal(_)
        )
    }

    /// Returns `true` when this error maps to an HTTP 4xx client error status.
    pub const fn is_client_error(&self) -> bool {
        matches!(self.http_status_code(), 400..=499)
    }

    /// Returns `true` when this error maps to an HTTP 5xx server error status.
    pub const fn is_server_error(&self) -> bool {
        matches!(self.http_status_code(), 500..=599)
    }

    /// Returns `true` when this error represents a missing room, peer, or track resource.
    pub const fn is_not_found(&self) -> bool {
        matches!(
            self,
            Self::RoomNotFound(_) | Self::PeerNotFound(_) | Self::TrackNotFound(_)
        )
    }

    /// Converts this error into a structured [`ErrorResponse`].
    pub fn to_response(&self) -> ErrorResponse {
        ErrorResponse::from(self)
    }
}

/// Standard structured API error response envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorResponse {
    /// Structured error details.
    pub error: ErrorDetail,
}

/// Inner payload of an [`ErrorResponse`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorDetail {
    /// Stable machine-readable error code.
    pub code: String,
    /// Human-readable error message.
    pub message: String,
    /// Indicates whether the client may reasonably retry the request.
    #[serde(default)]
    pub retryable: bool,
}

impl From<&AlvioError> for ErrorResponse {
    fn from(err: &AlvioError) -> Self {
        Self {
            error: ErrorDetail {
                code: err.code().to_string(),
                message: err.to_string(),
                retryable: err.is_retryable(),
            },
        }
    }
}

impl From<AlvioError> for ErrorResponse {
    fn from(err: AlvioError) -> Self {
        Self::from(&err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_code_mapping_and_http_status() {
        let cases = [
            (
                AlvioError::Config("bad".into()),
                "CONFIG_ERROR",
                500,
                false,
                false,
                true,
                false,
            ),
            (
                AlvioError::Validation("invalid".into()),
                "VALIDATION_ERROR",
                400,
                false,
                true,
                false,
                false,
            ),
            (
                AlvioError::RoomNotFound(RoomId::from("dev-room")),
                "ROOM_NOT_FOUND",
                404,
                false,
                true,
                false,
                true,
            ),
            (
                AlvioError::RoomFull(RoomId::from("dev-room")),
                "ROOM_FULL",
                409,
                false,
                true,
                false,
                false,
            ),
            (
                AlvioError::PeerNotFound(PeerId::from("peer-1")),
                "PEER_NOT_FOUND",
                404,
                false,
                true,
                false,
                true,
            ),
            (
                AlvioError::TrackNotFound(TrackId::from("trk-1")),
                "TRACK_NOT_FOUND",
                404,
                false,
                true,
                false,
                true,
            ),
            (
                AlvioError::Authentication("expired".into()),
                "AUTHENTICATION_FAILED",
                401,
                false,
                true,
                false,
                false,
            ),
            (
                AlvioError::Authorization("denied".into()),
                "AUTHORIZATION_FORBIDDEN",
                403,
                false,
                true,
                false,
                false,
            ),
            (
                AlvioError::Signaling("bad frame".into()),
                "SIGNALING_ERROR",
                400,
                false,
                true,
                false,
                false,
            ),
            (
                AlvioError::Transport("timeout".into()),
                "TRANSPORT_ERROR",
                502,
                true,
                false,
                true,
                false,
            ),
            (
                AlvioError::Media("codec".into()),
                "MEDIA_ROUTING_ERROR",
                500,
                false,
                false,
                true,
                false,
            ),
            (
                AlvioError::Storage("io".into()),
                "STORAGE_ERROR",
                503,
                true,
                false,
                true,
                false,
            ),
            (
                AlvioError::Internal("boom".into()),
                "INTERNAL_ERROR",
                500,
                true,
                false,
                true,
                false,
            ),
        ];

        for (
            err,
            expected_code,
            expected_status,
            expected_retryable,
            expected_client,
            expected_server,
            expected_not_found,
        ) in cases
        {
            assert_eq!(err.code(), expected_code);
            assert_eq!(err.http_status_code(), expected_status);
            assert_eq!(err.is_retryable(), expected_retryable);
            assert_eq!(err.is_client_error(), expected_client);
            assert_eq!(err.is_server_error(), expected_server);
            assert_eq!(err.is_not_found(), expected_not_found);
        }
    }

    #[test]
    fn test_error_response_conversion_and_json_roundtrip() {
        let err = AlvioError::Transport("DTLS handshake timed out".to_string());
        let resp = err.to_response();
        assert_eq!(resp.error.code, "TRANSPORT_ERROR");
        assert_eq!(
            resp.error.message,
            "WebRTC transport error: DTLS handshake timed out"
        );
        assert!(resp.error.retryable);

        let owned_resp: ErrorResponse = err.into();
        assert_eq!(owned_resp, resp);

        let json = serde_json::to_string(&resp).unwrap();
        let parsed: ErrorResponse = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, resp);

        // Ensure legacy JSON without `retryable` still deserializes cleanly.
        let legacy = r#"{"error":{"code":"ROOM_NOT_FOUND","message":"Room 'x' not found"}}"#;
        let legacy_parsed: ErrorResponse = serde_json::from_str(legacy).unwrap();
        assert!(!legacy_parsed.error.retryable);
    }
}
