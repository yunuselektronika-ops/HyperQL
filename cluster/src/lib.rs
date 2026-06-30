pub mod sharding;
pub mod replication;
pub mod membership;

pub use sharding::{
    ShardMap, Shard, ShardStrategy, ShardId, ShardVersion,
    ConsistentHash, Router, RouteInfo, RouteError, Rebalancer,
    RebalanceState, RebalancePhase,
    NodeId, hash_key_to_shard,
};
pub use replication::{
    WalEntry, WalOp, Lsn,
    ReplicationEngine, ReplicationMode, ReplicationResult,
    ReplicaState, ReplicaStatus,
    CatchupCoordinator, CatchupStrategy, CatchupStep, CatchupProgress,
    FailoverCoordinator, FailoverDecision, SplitBrainVerdict,
};
pub use membership::{
    Membership, Peer, PeerState,
    ShardEpoch, Epoch, Term,
    GossipProtocol, GossipMessage, GossipEffect,
    ClusterView,
};

use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq)]
pub enum NodeRole {
    Leader,
    Follower,
    Candidate,
}

#[derive(Debug, Clone)]
pub struct ClusterNode {
    pub id: NodeId,
    pub address: String,
    pub role: NodeRole,
    pub is_alive: bool,
    pub last_heartbeat: u64,
}

impl ClusterNode {
    pub fn new(id: NodeId, address: &str) -> Self {
        ClusterNode {
            id,
            address: address.to_string(),
            role: NodeRole::Follower,
            is_alive: true,
            last_heartbeat: now_secs(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ClusterConfig {
    pub nodes: Vec<ClusterNode>,
    pub replication_factor: usize,
    pub heartbeat_interval_ms: u64,
    pub election_timeout_ms: u64,
}

impl ClusterConfig {
    pub fn new(replication_factor: usize) -> Self {
        ClusterConfig {
            nodes: Vec::new(),
            replication_factor,
            heartbeat_interval_ms: 100,
            election_timeout_ms: 1000,
        }
    }

    pub fn add_node(&mut self, node: ClusterNode) {
        self.nodes.push(node);
    }

    pub fn remove_node(&mut self, node_id: NodeId) {
        self.nodes.retain(|n| n.id != node_id);
    }

    pub fn leader(&self) -> Option<&ClusterNode> {
        self.nodes.iter().find(|n| n.role == NodeRole::Leader)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum RaftState {
    Follower,
    Candidate,
    Leader,
}

pub trait ClusterTransport: Send + Sync {
    fn connect(&mut self, address: &str) -> Result<(), String>;
    fn disconnect(&mut self, node_id: NodeId) -> Result<(), String>;
    fn send(&self, node_id: NodeId, data: &[u8]) -> Result<(), String>;
    fn broadcast(&self, data: &[u8]) -> Result<(), String>;
    fn receive(&self) -> Result<Vec<(NodeId, Vec<u8>)>, String>;
}

pub struct ClusterManager {
    pub config: ClusterConfig,
    pub state: RaftState,
    pub current_term: u64,
    pub voted_for: Option<NodeId>,
    pub membership: Membership,
    pub router: Router,
    pub replication: ReplicationEngine,
    pub rebalancer: Rebalancer,
    pub failover: FailoverCoordinator,
    pub catchup: CatchupCoordinator,
    transport: Option<Box<dyn ClusterTransport>>,
}

impl ClusterManager {
    pub fn new(config: ClusterConfig, node_id: NodeId) -> Self {
        let membership = Membership::new(node_id);
        let replication_factor = config.replication_factor;
        let replication = ReplicationEngine::new(node_id, ReplicationMode::Sync, replication_factor);

        ClusterManager {
            config,
            state: RaftState::Follower,
            current_term: 0,
            voted_for: None,
            membership,
            router: Router::new(),
            replication,
            rebalancer: Rebalancer::new(),
            failover: FailoverCoordinator::new(node_id),
            catchup: CatchupCoordinator::new(node_id),
            transport: None,
        }
    }

    pub fn set_transport(&mut self, transport: Box<dyn ClusterTransport>) {
        self.transport = Some(transport);
    }

    pub fn init_from_config(&mut self) {
        for node in &self.config.nodes {
            self.membership.add_peer(node.id, &node.address);
        }
        let my_id = self.membership.my_id();
        self.membership.init_shard_epoch(0, my_id);
    }

    pub fn start_election(&mut self) {
        self.state = RaftState::Candidate;
        self.current_term += 1;
        self.voted_for = Some(self.membership.my_id());
    }

    pub fn become_leader(&mut self) {
        self.state = RaftState::Leader;
        let my_id = self.membership.my_id();
        for node in self.config.nodes.iter_mut() {
            if node.id == my_id {
                node.role = NodeRole::Leader;
            } else {
                node.role = NodeRole::Follower;
            }
        }
    }

    pub fn heartbeat(&mut self) {
        let now = now_secs();
        for node in self.config.nodes.iter_mut() {
            node.last_heartbeat = now;
        }
    }

    pub fn node_count(&self) -> usize {
        self.config.nodes.len()
    }

    pub fn alive_count(&self) -> usize {
        self.config.nodes.iter().filter(|n| n.is_alive).count()
    }

    pub fn is_leader(&self) -> bool {
        self.state == RaftState::Leader
    }

    pub fn my_id(&self) -> NodeId {
        self.membership.my_id()
    }

    pub fn install_shard_map(&mut self, map: ShardMap) {
        self.router.install_shard_map(map);
    }

    pub fn route_query(&self, table: &str, key: &str) -> Result<RouteInfo, RouteError> {
        self.router.route(table, key)
    }

    pub fn append_and_replicate(&mut self, shard_id: ShardId, tx_id: u64, op: WalOp, payload: Vec<u8>) -> ReplicationResult {
        let entry = self.replication.append_entry(
            WalEntry::new(shard_id, tx_id, op, payload)
        );
        self.replication.replicate(&entry)
    }

    pub fn ack_replica(&mut self, shard_id: ShardId, node_id: NodeId, lsn: Lsn) {
        self.replication.ack_received(shard_id, node_id, lsn);
    }

    pub fn perform_failover(&mut self, shard_id: ShardId, old_primary: NodeId) -> Option<FailoverDecision> {
        let replicas: Vec<ReplicaState> = self.replication.get_replicas(shard_id).into_iter().cloned().collect();
        let current_term = self.membership.shard_term(shard_id).unwrap_or(self.current_term);

        let decision = self.failover.decide(shard_id, old_primary, &replicas, current_term)?;

        if let Some(map) = self.router.get_shard_map_mut(&String::new()) {
            map.rebalance_primary(shard_id, decision.new_primary);
            map.bump_version();
        }

        self.membership.advance_shard_epoch(shard_id, decision.new_primary, 0);

        Some(decision)
    }

    pub fn start_rebalance(&mut self, shard_id: ShardId, table: &str, from_node: NodeId, to_node: NodeId) {
        self.rebalancer.start_rebalance(shard_id, table, from_node, to_node);
    }

    pub fn handle_stale_map(&mut self, table: &str, received_version: ShardVersion) -> bool {
        self.router.handle_stale_version(table, received_version)
    }

    pub fn cluster_view(&self) -> ClusterView {
        self.membership.cluster_view()
    }

    pub fn gossip_tick(&self) -> GossipMessage {
        let mut gossip = GossipProtocol::new(Membership::new(self.my_id()));
        gossip.tick(3)
    }

    pub fn gossip_receive(&mut self, msg: &GossipMessage) -> Vec<GossipEffect> {
        let mut gossip = GossipProtocol::new(Membership::new(self.my_id()));
        gossip.receive_message(msg)
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cluster_node_creation() {
        let node = ClusterNode::new(1, "127.0.0.1:5432");
        assert_eq!(node.id, 1);
        assert_eq!(node.role, NodeRole::Follower);
        assert!(node.is_alive);
    }

    #[test]
    fn test_cluster_config() {
        let mut config = ClusterConfig::new(3);
        config.add_node(ClusterNode::new(1, "node1:5432"));
        config.add_node(ClusterNode::new(2, "node2:5432"));
        assert_eq!(config.nodes.len(), 2);
        assert_eq!(config.replication_factor, 3);
    }

    #[test]
    fn test_cluster_manager_creation() {
        let config = ClusterConfig::new(3);
        let mut manager = ClusterManager::new(config, 1);
        manager.init_from_config();
        assert_eq!(manager.state, RaftState::Follower);
        assert_eq!(manager.my_id(), 1);
        assert!(!manager.is_leader());
    }

    #[test]
    fn test_leader_election() {
        let config = ClusterConfig::new(3);
        let mut manager = ClusterManager::new(config, 1);
        manager.init_from_config();
        manager.start_election();
        assert_eq!(manager.current_term, 1);
        assert_eq!(manager.state, RaftState::Candidate);
        manager.become_leader();
        assert!(manager.is_leader());
        assert_eq!(manager.state, RaftState::Leader);
    }

    #[test]
    fn test_heartbeat() {
        let mut config = ClusterConfig::new(2);
        config.add_node(ClusterNode::new(1, "node1"));
        config.add_node(ClusterNode::new(2, "node2"));
        let mut manager = ClusterManager::new(config, 1);
        manager.init_from_config();
        manager.become_leader();
        manager.heartbeat();
        for node in &manager.config.nodes {
            assert!(node.last_heartbeat > 0);
        }
    }

    #[test]
    fn test_remove_node() {
        let mut config = ClusterConfig::new(2);
        config.add_node(ClusterNode::new(1, "node1"));
        config.add_node(ClusterNode::new(2, "node2"));
        config.remove_node(1);
        assert_eq!(config.nodes.len(), 1);
        assert_eq!(config.nodes[0].id, 2);
    }

    #[test]
    fn test_route_and_shard_map() {
        let config = ClusterConfig::new(3);
        let mut manager = ClusterManager::new(config, 1);
        manager.init_from_config();

        let mut map = ShardMap::new("users", 8, ShardStrategy::Hash);
        for i in 0..8u32 {
            map.assign_node(i, (i % 3 + 1) as u64, true);
        }
        manager.install_shard_map(map);

        let route = manager.route_query("users", "alice").unwrap();
        assert!(route.target_node >= 1 && route.target_node <= 3);
    }

    #[test]
    fn test_append_and_replicate() {
        let config = ClusterConfig::new(3);
        let mut manager = ClusterManager::new(config, 1);
        manager.init_from_config();
        manager.replication.register_replica(0, 2, ReplicationMode::Sync);
        manager.replication.register_replica(0, 3, ReplicationMode::Sync);

        let result = manager.append_and_replicate(0, 1, WalOp::Insert, b"data".to_vec());
        assert!(result.quorum_met);
        assert!(result.lsn > 0);
    }

    #[test]
    fn test_perform_failover() {
        let config = ClusterConfig::new(3);
        let mut manager = ClusterManager::new(config, 1);
        manager.init_from_config();

        manager.replication.register_replica(0, 2, ReplicationMode::Sync);
        manager.replication.register_replica(0, 3, ReplicationMode::Sync);

        for i in 0..5 {
            let e = manager.replication.append_entry(WalEntry::new(0, i, WalOp::Insert, vec![]));
            manager.replication.ack_received(0, 2, e.lsn);
            manager.replication.ack_received(0, 3, e.lsn);
        }

        let decision = manager.perform_failover(0, 1);
        assert!(decision.is_some());
        let d = decision.unwrap();
        assert_eq!(d.old_primary, 1);
    }

    #[test]
    fn test_cluster_view() {
        let config = ClusterConfig::new(3);
        let mut manager = ClusterManager::new(config, 1);
        manager.init_from_config();
        let view = manager.cluster_view();
        assert!(view.nodes.is_empty());
    }

    #[test]
    fn test_stale_map_detection() {
        let config = ClusterConfig::new(3);
        let mut manager = ClusterManager::new(config, 1);
        manager.init_from_config();

        let mut map = ShardMap::new("users", 4, ShardStrategy::Hash);
        map.assign_node(0, 1, true);
        manager.install_shard_map(map);

        assert!(manager.handle_stale_map("users", 5));
        assert!(!manager.handle_stale_map("users", 1));
    }

    #[test]
    fn test_shard_map_routing_integration() {
        let mut map = ShardMap::new("orders", 16, ShardStrategy::Hash);
        for i in 0..16u32 {
            map.assign_node(i, 1, true);
            map.assign_node(i, 2, false);
        }

        let mut router = Router::new();
        router.install_shard_map(map);

        let route = router.route("orders", "order_42").unwrap();
        assert_eq!(route.target_node, 1);
        assert!(!route.replica_fallback.is_empty());
    }
}
