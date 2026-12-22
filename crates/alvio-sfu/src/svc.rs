//! Dependency-safe VP9/AV1 SVC (Scalable Video Coding) spatial & temporal layer filter.

/// Target spatial and temporal layer indices requested by a subscriber.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SvcLayerTarget {
    pub spatial: u8,
    pub temporal: u8,
}

impl Default for SvcLayerTarget {
    fn default() -> Self {
        Self {
            spatial: 2,
            temporal: 2,
        }
    }
}

/// Extracted SVC packet metadata used by the forwarding filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SvcPacketDescriptor {
    pub spatial: u8,
    pub temporal: u8,
    pub is_keyframe: bool,
    pub is_end_of_frame: bool,
}

/// Stateful per-consumer SVC filter supporting instant temporal shedding and
/// keyframe-synchronized spatial layer upgrades.
#[derive(Debug, Clone)]
pub struct SvcLayerFilter {
    current_spatial: u8,
    target_spatial: u8,
    target_temporal: u8,
}

impl SvcLayerFilter {
    pub fn new(initial: SvcLayerTarget) -> Self {
        Self {
            current_spatial: initial.spatial,
            target_spatial: initial.spatial,
            target_temporal: initial.temporal,
        }
    }

    pub fn set_target(&mut self, target: SvcLayerTarget) {
        self.target_temporal = target.temporal;
        self.target_spatial = target.spatial;
        if target.spatial < self.current_spatial {
            self.current_spatial = target.spatial;
        }
    }

    pub fn current_spatial(&self) -> u8 {
        self.current_spatial
    }

    pub fn target(&self) -> SvcLayerTarget {
        SvcLayerTarget {
            spatial: self.target_spatial,
            temporal: self.target_temporal,
        }
    }

    /// Returns `true` when the packet satisfies the active dependency-safe SVC layer envelope.
    pub fn should_forward(&mut self, desc: SvcPacketDescriptor) -> bool {
        if desc.temporal > self.target_temporal {
            return false;
        }
        if self.current_spatial < self.target_spatial
            && desc.is_keyframe
            && desc.spatial <= self.target_spatial
        {
            self.current_spatial = self.target_spatial;
        }
        desc.spatial <= self.current_spatial
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_svc_spatial_upgrade_waits_for_keyframe_and_temporal_sheds_immediately() {
        let mut filter = SvcLayerFilter::new(SvcLayerTarget {
            spatial: 0,
            temporal: 2,
        });

        assert!(filter.should_forward(SvcPacketDescriptor {
            spatial: 0,
            temporal: 1,
            is_keyframe: false,
            is_end_of_frame: true,
        }));
        assert!(!filter.should_forward(SvcPacketDescriptor {
            spatial: 1,
            temporal: 0,
            is_keyframe: false,
            is_end_of_frame: true,
        }));

        filter.set_target(SvcLayerTarget {
            spatial: 2,
            temporal: 1,
        });
        assert_eq!(filter.current_spatial(), 0);
        assert!(!filter.should_forward(SvcPacketDescriptor {
            spatial: 0,
            temporal: 2,
            is_keyframe: false,
            is_end_of_frame: true,
        }));
        assert!(!filter.should_forward(SvcPacketDescriptor {
            spatial: 2,
            temporal: 0,
            is_keyframe: false,
            is_end_of_frame: true,
        }));
        assert!(filter.should_forward(SvcPacketDescriptor {
            spatial: 2,
            temporal: 0,
            is_keyframe: true,
            is_end_of_frame: true,
        }));
        assert_eq!(filter.current_spatial(), 2);

        filter.set_target(SvcLayerTarget {
            spatial: 1,
            temporal: 1,
        });
        assert_eq!(filter.current_spatial(), 1);
    }
}
