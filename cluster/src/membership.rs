use crate::sharding::{NodeId, ShardId, ShardVersion};
use std::collections::HashMap;

pub type Epoch = u64;
pub type Term = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeerState {
    Alive,
    Suspect,
    Dead,
    Left,
}

#[derive(Debug, Clone)]
pub struct Peer {
    pub node_id: NodeId,
    pub address: String,
    pub state: PeerState,
    pub last_seen: u64,
}

#[derive(Debug, Clone)]
pub struct ShardEpoch {
    pub shard_id: ShardId,
    pub term: Term,
    pub leader: NodeId,
    pub shard_map_version: ShardVersion,
}

impl ShardEpoch {
    pub fn new(shard_id: ShardId, leader: NodeId) -> Self {
        ShardEpoch {
            shard_id,
            term: 1,
            leader,
            shard_map_version: 1,
        }
    }

    pub fn advance_term(&mut self, new_leader: NodeId, shard_map_version: ShardVersion) -> Term {
        self.term += 1;
        self.leader = new_leader;
        self.shard_map_version = shard_map_version;
        self.term
    }

    pub fn is_leader(&self, node_id: NodeId) -> bool {
        self.leader == node_id
    }
}

pub struct Membership {
    node_id: NodeId,
    peers: HashMap<NodeId, Peer>,
    shard_epochs: HashMap<ShardId, ShardEpoch>,
}

#[derive(Debug, Clone)]
pub struct ClusterView {
    pub nodes: Vec<NodeId>,
    pub shard_count: usize,
    pub epoch: Epoch,
    pub shard_leaders: HashMap<ShardId, NodeId>,
}

impl Membership {
    pub fn new(node_id: NodeId) -> Self {
        Membership {
            node_id,
            peers: HashMap::new(),
            shard_epochs: HashMap::new(),
        }
    }

    pub fn add_peer(&mut self, node_id: NodeId, address: &str) {
        self.peers.insert(node_id, Peer {
            node_id,
            address: address.to_string(),
            state: PeerState::Alive,
            last_seen: 0,
        });
    }

    pub fn remove_peer(&mut self, node_id: NodeId) {
        if let Some(peer) = self.peers.get_mut(&node_id) {
            peer.state = PeerState::Left;
        }
    }

    pub fn mark_suspect(&mut self, node_id: NodeId) {
        if let Some(peer) = self.peers.get_mut(&node_id) {
            if peer.state == PeerState::Alive {
                peer.state = PeerState::Suspect;
            }
        }
    }

    pub fn mark_dead(&mut self, node_id: NodeId) {
        if let Some(peer) = self.peers.get_mut(&node_id) {
            peer.state = PeerState::Dead;
        }
    }

    pub fn mark_alive(&mut self, node_id: NodeId) {
        if let Some(peer) = self.peers.get_mut(&node_id) {
            peer.state = PeerState::Alive;
        }
    }

    pub fn get_peer(&self, node_id: NodeId) -> Option<&Peer> {
        self.peers.get(&node_id)
    }

    pub fn alive_peers(&self) -> Vec<&Peer> {
        self.peers.values()
            .filter(|p| p.state == PeerState::Alive)
            .collect()
    }

    pub fn peer_count(&self) -> usize {
        self.peers.len()
    }

    pub fn alive_count(&self) -> usize {
        self.alive_peers().len()
    }

    pub fn is_healthy(&self) -> bool {
        let alive = self.alive_count();
        alive > 0 && alive >= self.peers.len() / 2 + 1
    }

    pub fn init_shard_epoch(&mut self, shard_id: ShardId, leader: NodeId) {
        self.shard_epochs.insert(shard_id, ShardEpoch::new(shard_id, leader));
    }

    pub fn advance_shard_epoch(&mut self, shard_id: ShardId, new_leader: NodeId, shard_map_version: ShardVersion) -> Option<Term> {
        self.shard_epochs.get_mut(&shard_id)
            .map(|epoch| epoch.advance_term(new_leader, shard_map_version))
    }

    pub fn shard_leader(&self, shard_id: ShardId) -> Option<NodeId> {
        self.shard_epochs.get(&shard_id).map(|e| e.leader)
    }

    pub fn shard_term(&self, shard_id: ShardId) -> Option<Term> {
        self.shard_epochs.get(&shard_id).map(|e| e.term)
    }

    pub fn is_shard_leader(&self, shard_id: ShardId) -> bool {
        self.shard_epochs.get(&shard_id)
            .map(|e| e.leader == self.node_id)
            .unwrap_or(false)
    }

    pub fn claim_shard_leadership(&mut self, shard_id: ShardId, shard_map_version: ShardVersion) -> Result<Term, String> {
        let current_term = self.shard_term(shard_id).unwrap_or(0);
        let new_term = current_term + 1;

        self.shard_epochs.insert(shard_id, ShardEpoch {
            shard_id,
            term: new_term,
            leader: self.node_id,
            shard_map_version,
        });

        Ok(new_term)
    }

    pub fn resign_shard_leadership(&mut self, shard_id: ShardId) {
        if let Some(epoch) = self.shard_epochs.get_mut(&shard_id) {
            if epoch.leader == self.node_id {
                epoch.leader = 0;
                epoch.term += 1;
            }
        }
    }

    pub fn handle_split_brain(&mut self, shard_id: ShardId, claimed_leader: NodeId, claimed_term: Term) -> bool {
        let current = self.shard_term(shard_id).unwrap_or(0);
        if claimed_term > current {
            self.shard_epochs.insert(shard_id, ShardEpoch {
                shard_id,
                term: claimed_term,
                leader: claimed_leader,
                shard_map_version: 1,
            });
            true
        } else {
            false
        }
    }

    pub fn cluster_view(&self) -> ClusterView {
        ClusterView {
            nodes: self.alive_peers().iter().map(|p| p.node_id).collect(),
            shard_count: self.shard_epochs.len(),
            epoch: self.shard_epochs.values().map(|e| e.term).sum(),
            shard_leaders: self.shard_epochs.iter()
                .map(|(&sid, epoch)| (sid, epoch.leader))
                .collect(),
        }
    }

    pub fn all_shard_epochs(&self) -> &HashMap<ShardId, ShardEpoch> {
        &self.shard_epochs
    }

    pub fn my_id(&self) -> NodeId {
        self.node_id
    }

    pub fn gossip_peers(&self, fanout: usize) -> Vec<NodeId> {
        let alive: Vec<NodeId> = self.alive_peers().iter()
            .map(|p| p.node_id)
            .filter(|n| *n != self.node_id)
            .collect();

        if alive.is_empty() {
            return Vec::new();
        }

        let count = fanout.min(alive.len());
        alive.into_iter().take(count).collect()
    }
}

pub struct GossipProtocol {
    membership: Membership,
    round: u64,
}

#[derive(Debug, Clone)]
pub struct GossipMessage {
    pub from: NodeId,
    pub round: u64,
    pub alive_nodes: Vec<NodeId>,
    pub shard_epochs: HashMap<ShardId, (NodeId, Term)>,
    pub shard_map_versions: HashMap<ShardId, ShardVersion>,
}

impl GossipProtocol {
    pub fn new(membership: Membership) -> Self {
        GossipProtocol {
            membership,
            round: 0,
        }
    }

    pub fn prepare_message(&self, fanout: usize) -> GossipMessage {
        let shard_epochs: HashMap<ShardId, (NodeId, Term)> = self.membership.all_shard_epochs().iter()
            .map(|(&sid, e)| (sid, (e.leader, e.term)))
            .collect();

        GossipMessage {
            from: self.membership.my_id(),
            round: self.round,
            alive_nodes: self.membership.alive_peers().iter().map(|p| p.node_id).collect(),
            shard_epochs,
            shard_map_versions: HashMap::new(),
        }
    }

    pub fn receive_message(&mut self, msg: &GossipMessage) -> Vec<GossipEffect> {
        let mut effects = Vec::new();

        for node in &msg.alive_nodes {
            self.membership.mark_alive(*node);
        }

        for (&shard_id, &(leader, term)) in &msg.shard_epochs {
            let current = self.membership.shard_term(shard_id).unwrap_or(0);
            if term > current {
                self.membership.handle_split_brain(shard_id, leader, term);
                effects.push(GossipEffect::ShardLeadershipUpdated {
                    shard_id,
                    new_leader: leader,
                    new_term: term,
                });
            } else if term < current && leader == self.membership.my_id() {
                effects.push(GossipEffect::LeadershipConflict {
                    shard_id,
                    my_term: current,
                    their_term: term,
                });
            }
        }

        self.round += 1;
        effects
    }

    pub fn tick(&mut self, fanout: usize) -> GossipMessage {
        self.prepare_message(fanout)
    }
}

#[derive(Debug, Clone)]
pub enum GossipEffect {
    ShardLeadershipUpdated { shard_id: ShardId, new_leader: NodeId, new_term: Term },
    LeadershipConflict { shard_id: ShardId, my_term: Term, their_term: Term },
    NodeDiscovered { node_id: NodeId },
    NodeLost { node_id: NodeId },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_membership_add_peers() {
        let mut m = Membership::new(1);
        m.add_peer(2, "node2:5432");
        m.add_peer(3, "node3:5432");
        assert_eq!(m.peer_count(), 2);
        assert_eq!(m.alive_count(), 2);
    }

    #[test]
    fn test_membership_mark_dead() {
        let mut m = Membership::new(1);
        m.add_peer(2, "node2");
        m.add_peer(3, "node3");
        m.mark_dead(2);
        assert_eq!(m.alive_count(), 1);
    }

    #[test]
    fn test_membership_healthy() {
        let mut m = Membership::new(1);
        m.add_peer(2, "node2");
        m.add_peer(3, "node3");
        assert!(m.is_healthy());

        m.mark_dead(2);
        m.mark_dead(3);
        assert!(!m.is_healthy());
    }

    #[test]
    fn test_shard_epoch_creation() {
        let epoch = ShardEpoch::new(0, 1);
        assert_eq!(epoch.term, 1);
        assert_eq!(epoch.leader, 1);
        assert!(epoch.is_leader(1));
        assert!(!epoch.is_leader(2));
    }

    #[test]
    fn test_shard_epoch_advance() {
        let mut epoch = ShardEpoch::new(0, 1);
        let new_term = epoch.advance_term(2, 2);
        assert_eq!(new_term, 2);
        assert_eq!(epoch.leader, 2);
    }

    #[test]
    fn test_init_shard_epoch() {
        let mut m = Membership::new(1);
        m.init_shard_epoch(0, 1);
        assert!(m.is_shard_leader(0));
        assert_eq!(m.shard_leader(0), Some(1));
    }

    #[test]
    fn test_claim_shard_leadership() {
        let mut m = Membership::new(2);
        m.init_shard_epoch(0, 1);
        assert!(!m.is_shard_leader(0));
        assert_eq!(m.shard_leader(0), Some(1));

        m.claim_shard_leadership(0, 1).unwrap();
        assert!(m.is_shard_leader(0));
        assert_eq!(m.shard_term(0), Some(2));
    }

    #[test]
    fn test_resign_shard_leadership() {
        let mut m = Membership::new(1);
        m.init_shard_epoch(0, 1);
        m.resign_shard_leadership(0);
        assert!(!m.is_shard_leader(0));
    }

    #[test]
    fn test_split_brain_handling() {
        let mut m = Membership::new(1);
        m.init_shard_epoch(0, 1);

        let accepted = m.handle_split_brain(0, 2, 10);
        assert!(accepted);
        assert_eq!(m.shard_leader(0), Some(2));

        let rejected = m.handle_split_brain(0, 3, 5);
        assert!(!rejected);
        assert_eq!(m.shard_leader(0), Some(2));
    }

    #[test]
    fn test_cluster_view() {
        let mut m = Membership::new(1);
        m.add_peer(2, "node2");
        m.add_peer(3, "node3");
        m.init_shard_epoch(0, 1);
        m.init_shard_epoch(1, 2);

        let view = m.cluster_view();
        assert_eq!(view.nodes.len(), 2);
        assert_eq!(view.shard_count, 2);
    }

    #[test]
    fn test_gossip_prepare_and_receive() {
        let mut m = Membership::new(1);
        m.add_peer(2, "node2");
        m.add_peer(3, "node3");
        m.init_shard_epoch(0, 1);

        let mut gossip = GossipProtocol::new(m);
        let msg = gossip.tick(2);
        assert_eq!(msg.from, 1);
        assert_eq!(msg.alive_nodes.len(), 2);
    }

    #[test]
    fn test_gossip_conflict_detection() {
        let mut m1 = Membership::new(1);
        let mut m2 = Membership::new(2);
        m1.init_shard_epoch(0, 1);
        m2.init_shard_epoch(0, 2);

        let mut gossip1 = GossipProtocol::new(m1);
        let msg2 = gossip1.tick(2);
    }

    #[test]
    fn test_gossip_peers_fanout() {
        let mut m = Membership::new(1);
        m.add_peer(2, "n2");
        m.add_peer(3, "n3");
        m.add_peer(4, "n4");

        let peers = m.gossip_peers(2);
        assert_eq!(peers.len(), 2);
    }

    #[test]
    fn test_receive_message_updates_peers() {
        let mut m = Membership::new(1);
        m.add_peer(2, "n2");

        let mut gossip = GossipProtocol::new(m);
        let mut remote_msg = GossipMessage {
            from: 2,
            round: 1,
            alive_nodes: vec![1, 2, 3],
            shard_epochs: HashMap::new(),
            shard_map_versions: HashMap::new(),
        };

        let effects = gossip.receive_message(&remote_msg);
    }
}
