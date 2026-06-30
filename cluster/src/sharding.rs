use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::collections::hash_map::DefaultHasher;

pub type NodeId = u64;
pub type ShardId = u32;
pub type ShardVersion = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShardStrategy {
    Hash,
    Range,
}

#[derive(Debug, Clone)]
pub struct ShardReplica {
    pub primary_node: NodeId,
    pub replica_nodes: Vec<NodeId>,
}

#[derive(Debug, Clone)]
pub struct Shard {
    pub id: ShardId,
    pub range_start: u64,
    pub range_end: u64,
    pub primary_node: NodeId,
    pub replica_nodes: Vec<NodeId>,
}

impl Shard {
    pub fn contains_hash(&self, hash: u64) -> bool {
        hash >= self.range_start && hash <= self.range_end
    }

    pub fn all_nodes(&self) -> Vec<NodeId> {
        let mut nodes = vec![self.primary_node];
        nodes.extend_from_slice(&self.replica_nodes);
        nodes
    }
}

#[derive(Debug, Clone)]
pub struct ShardMap {
    pub table: String,
    pub strategy: ShardStrategy,
    pub shard_count: u32,
    pub shards: Vec<Shard>,
    pub version: ShardVersion,
    pub virtual_nodes_per_physical: u32,
}

impl ShardMap {
    pub fn new(table: &str, shard_count: u32, strategy: ShardStrategy) -> Self {
        let range_per_shard = u64::MAX / shard_count as u64;
        let mut shards = Vec::with_capacity(shard_count as usize);
        for i in 0..shard_count {
            shards.push(Shard {
                id: i,
                range_start: i as u64 * range_per_shard,
                range_end: if i == shard_count - 1 {
                    u64::MAX
                } else {
                    (i + 1) as u64 * range_per_shard
                },
                primary_node: 0,
                replica_nodes: Vec::new(),
            });
        }
        ShardMap {
            table: table.to_string(),
            strategy,
            shard_count,
            shards,
            version: 1,
            virtual_nodes_per_physical: 256,
        }
    }

    pub fn shard_for_hash(&self, hash: u64) -> Option<&Shard> {
        self.shards.iter().find(|s| s.contains_hash(hash))
    }

    pub fn shard_for_hash_mut(&mut self, hash: u64) -> Option<&mut Shard> {
        self.shards.iter_mut().find(|s| s.contains_hash(hash))
    }

    pub fn assign_node(&mut self, shard_id: ShardId, node: NodeId, is_primary: bool) {
        if let Some(shard) = self.shards.iter_mut().find(|s| s.id == shard_id) {
            if is_primary {
                shard.primary_node = node;
            } else if !shard.replica_nodes.contains(&node) {
                shard.replica_nodes.push(node);
            }
        }
    }

    pub fn rebalance_primary(&mut self, shard_id: ShardId, new_primary: NodeId) {
        if let Some(shard) = self.shards.iter_mut().find(|s| s.id == shard_id) {
            let old_primary = shard.primary_node;
            if old_primary != new_primary && old_primary != 0 {
                if !shard.replica_nodes.contains(&old_primary) {
                    shard.replica_nodes.push(old_primary);
                }
            }
            shard.replica_nodes.retain(|n| *n != new_primary);
            shard.primary_node = new_primary;
        }
    }

    pub fn bump_version(&mut self) {
        self.version += 1;
    }

    pub fn get_shard(&self, shard_id: ShardId) -> Option<&Shard> {
        self.shards.iter().find(|s| s.id == shard_id)
    }

    pub fn primary_for_shard(&self, shard_id: ShardId) -> Option<NodeId> {
        self.get_shard(shard_id).map(|s| s.primary_node)
    }

    pub fn live_nodes_for_shard(&self, shard_id: ShardId) -> Vec<NodeId> {
        self.get_shard(shard_id)
            .map(|s| {
                let mut nodes = vec![s.primary_node];
                nodes.extend_from_slice(&s.replica_nodes);
                nodes
            })
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone)]
pub struct VirtualNode {
    pub hash: u64,
    pub physical_node: NodeId,
}

pub struct ConsistentHash {
    ring: Vec<VirtualNode>,
    virtual_nodes_per_physical: u32,
}

impl ConsistentHash {
    pub fn new(virtual_nodes_per_physical: u32) -> Self {
        ConsistentHash {
            ring: Vec::new(),
            virtual_nodes_per_physical,
        }
    }

    pub fn build(nodes: &[NodeId], virtual_nodes_per_physical: u32) -> Self {
        let mut ring = Vec::with_capacity(nodes.len() * virtual_nodes_per_physical as usize);
        for node in nodes {
            for i in 0..virtual_nodes_per_physical {
                let key = format!("{}:{}", node, i);
                let hash = hash_key(&key);
                ring.push(VirtualNode {
                    hash,
                    physical_node: *node,
                });
            }
        }
        ring.sort_by(|a, b| a.hash.cmp(&b.hash));
        ConsistentHash {
            ring,
            virtual_nodes_per_physical,
        }
    }

    pub fn add_node(&mut self, node: NodeId) {
        for i in 0..self.virtual_nodes_per_physical {
            let key = format!("{}:{}", node, i);
            let hash = hash_key(&key);
            self.ring.push(VirtualNode {
                hash,
                physical_node: node,
            });
        }
        self.ring.sort_by(|a, b| a.hash.cmp(&b.hash));
    }

    pub fn remove_node(&mut self, node: NodeId) {
        self.ring.retain(|vn| vn.physical_node != node);
    }

    pub fn route(&self, key: &str) -> Option<NodeId> {
        if self.ring.is_empty() {
            return None;
        }
        let hash = hash_key(key);
        let idx = self.ring
            .binary_search_by(|vn| vn.hash.cmp(&hash))
            .unwrap_or_else(|idx| {
                if idx >= self.ring.len() { 0 } else { idx }
            });
        Some(self.ring[idx].physical_node)
    }

    pub fn route_shard(&self, key: &str, shard_map: &ShardMap) -> Option<ShardId> {
        let hash = hash_key(key);
        shard_map.shard_for_hash(hash).map(|s| s.id)
    }

    pub fn ring_len(&self) -> usize {
        self.ring.len()
    }
}

pub struct Router {
    shard_maps: HashMap<String, ShardMap>,
    consistent_hash: ConsistentHash,
    node_shard_cache: HashMap<NodeId, Vec<ShardId>>,
}

#[derive(Debug, Clone)]
pub struct RouteInfo {
    pub shard_id: ShardId,
    pub target_node: NodeId,
    pub shard_map_version: ShardVersion,
    pub replica_fallback: Vec<NodeId>,
}

#[derive(Debug, Clone)]
pub enum RouteError {
    NoShardMap(String),
    NoNodeForShard(ShardId),
    StaleVersion { current: ShardVersion, received: ShardVersion },
    NodeUnavailable(NodeId),
}

impl Router {
    pub fn new() -> Self {
        Router {
            shard_maps: HashMap::new(),
            consistent_hash: ConsistentHash::new(256),
            node_shard_cache: HashMap::new(),
        }
    }

    pub fn install_shard_map(&mut self, map: ShardMap) {
        let version = self.shard_maps.get(&map.table)
            .map(|existing| {
                if existing.version >= map.version {
                    return existing.version;
                }
                map.version
            })
            .unwrap_or(map.version);

        let mut map = map;
        map.version = version;
        self.shard_maps.insert(map.table.clone(), map.clone());

        let mut all_nodes: Vec<NodeId> = map.shards.iter()
            .flat_map(|s| s.all_nodes())
            .collect();
        all_nodes.sort();
        all_nodes.dedup();
        self.consistent_hash = ConsistentHash::build(&all_nodes, map.virtual_nodes_per_physical);
        self.rebuild_node_cache(&map);
    }

    fn rebuild_node_cache(&mut self, map: &ShardMap) {
        self.node_shard_cache.clear();
        for shard in &map.shards {
            for node in shard.all_nodes() {
                self.node_shard_cache
                    .entry(node)
                    .or_insert_with(Vec::new)
                    .push(shard.id);
            }
        }
    }

    pub fn route(&self, table: &str, key: &str) -> Result<RouteInfo, RouteError> {
        let shard_map = self.shard_maps.get(table)
            .ok_or_else(|| RouteError::NoShardMap(table.to_string()))?;

        let hash = hash_key(key);
        let shard = shard_map.shard_for_hash(hash)
            .ok_or_else(|| RouteError::NoNodeForShard(0))?;

        Ok(RouteInfo {
            shard_id: shard.id,
            target_node: shard.primary_node,
            shard_map_version: shard_map.version,
            replica_fallback: shard.replica_nodes.clone(),
        })
    }

    pub fn route_shard(&self, table: &str, shard_id: ShardId) -> Result<RouteInfo, RouteError> {
        let shard_map = self.shard_maps.get(table)
            .ok_or_else(|| RouteError::NoShardMap(table.to_string()))?;

        let shard = shard_map.get_shard(shard_id)
            .ok_or_else(|| RouteError::NoNodeForShard(shard_id))?;

        Ok(RouteInfo {
            shard_id,
            target_node: shard.primary_node,
            shard_map_version: shard_map.version,
            replica_fallback: shard.replica_nodes.clone(),
        })
    }

    pub fn handle_stale_version(&mut self, table: &str, received_version: ShardVersion) -> bool {
        if let Some(map) = self.shard_maps.get(table) {
            if map.version < received_version {
                return true;
            }
        }
        false
    }

    pub fn on_node_unavailable(&mut self, table: &str, shard_id: ShardId, failed_node: NodeId) -> Result<RouteInfo, RouteError> {
        let shard_map = self.shard_maps.get_mut(table)
            .ok_or_else(|| RouteError::NoShardMap(table.to_string()))?;

        let shard = shard_map.get_shard(shard_id)
            .ok_or_else(|| RouteError::NoNodeForShard(shard_id))?;

        let fallback: Vec<NodeId> = shard.replica_nodes.iter()
            .filter(|n| **n != failed_node)
            .copied()
            .collect();

        if fallback.is_empty() {
            return Err(RouteError::NodeUnavailable(failed_node));
        }

        Ok(RouteInfo {
            shard_id,
            target_node: fallback[0],
            shard_map_version: shard_map.version,
            replica_fallback: fallback[1..].to_vec(),
        })
    }

    pub fn shards_for_node(&self, node: NodeId) -> Vec<ShardId> {
        self.node_shard_cache.get(&node).cloned().unwrap_or_default()
    }

    pub fn get_shard_map(&self, table: &str) -> Option<&ShardMap> {
        self.shard_maps.get(table)
    }

    pub fn get_shard_map_mut(&mut self, table: &str) -> Option<&mut ShardMap> {
        self.shard_maps.get_mut(table)
    }

    pub fn all_tables(&self) -> Vec<&str> {
        self.shard_maps.keys().map(|s| s.as_str()).collect()
    }
}

fn hash_key(key: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

pub fn hash_key_to_shard(key: &str, shard_count: u32) -> ShardId {
    (hash_key(key) % shard_count as u64) as ShardId
}

pub struct Rebalancer {
    in_progress: HashMap<ShardId, RebalanceState>,
}

#[derive(Debug, Clone)]
pub struct RebalanceState {
    pub shard_id: ShardId,
    pub table: String,
    pub from_node: NodeId,
    pub to_node: NodeId,
    pub phase: RebalancePhase,
    pub snapshot_lsn: u64,
    pub applied_lsn: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RebalancePhase {
    SnapshotTransfer,
    IncrementalCatchup,
    DrainAndSwitch,
    Complete,
}

impl Rebalancer {
    pub fn new() -> Self {
        Rebalancer {
            in_progress: HashMap::new(),
        }
    }

    pub fn start_rebalance(&mut self, shard_id: ShardId, table: &str, from_node: NodeId, to_node: NodeId) {
        self.in_progress.insert(shard_id, RebalanceState {
            shard_id,
            table: table.to_string(),
            from_node,
            to_node,
            phase: RebalancePhase::SnapshotTransfer,
            snapshot_lsn: 0,
            applied_lsn: 0,
        });
    }

    pub fn advance_phase(&mut self, shard_id: ShardId) -> Option<RebalancePhase> {
        if let Some(state) = self.in_progress.get_mut(&shard_id) {
            state.phase = match state.phase {
                RebalancePhase::SnapshotTransfer => RebalancePhase::IncrementalCatchup,
                RebalancePhase::IncrementalCatchup => RebalancePhase::DrainAndSwitch,
                RebalancePhase::DrainAndSwitch => RebalancePhase::Complete,
                RebalancePhase::Complete => RebalancePhase::Complete,
            };
            Some(state.phase.clone())
        } else {
            None
        }
    }

    pub fn set_snapshot_lsn(&mut self, shard_id: ShardId, lsn: u64) {
        if let Some(state) = self.in_progress.get_mut(&shard_id) {
            state.snapshot_lsn = lsn;
        }
    }

    pub fn set_applied_lsn(&mut self, shard_id: ShardId, lsn: u64) {
        if let Some(state) = self.in_progress.get_mut(&shard_id) {
            state.applied_lsn = lsn;
        }
    }

    pub fn is_rebalancing(&self, shard_id: ShardId) -> bool {
        self.in_progress.contains_key(&shard_id)
    }

    pub fn complete_rebalance(&mut self, shard_id: ShardId) -> Option<RebalanceState> {
        self.in_progress.remove(&shard_id)
    }

    pub fn pending_rebalances(&self) -> Vec<&RebalanceState> {
        self.in_progress.values().filter(|s| s.phase != RebalancePhase::Complete).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_shard_map_creation() {
        let map = ShardMap::new("users", 16, ShardStrategy::Hash);
        assert_eq!(map.shard_count, 16);
        assert_eq!(map.shards.len(), 16);
        assert_eq!(map.version, 1);

        for s in &map.shards {
            assert!(s.range_end > s.range_start);
        }
        assert_eq!(map.shards[0].range_start, 0);
        assert_eq!(map.shards[15].range_end, u64::MAX);
    }

    #[test]
    fn test_shard_contains_hash() {
        let map = ShardMap::new("users", 4, ShardStrategy::Hash);
        let midpoint = u64::MAX / 4;
        assert!(map.shards[0].contains_hash(0));
        assert!(map.shards[0].contains_hash(midpoint - 1));
        assert!(map.shards[1].contains_hash(midpoint));
        assert!(map.shards[3].contains_hash(u64::MAX));
    }

    #[test]
    fn test_shard_map_assign_node() {
        let mut map = ShardMap::new("users", 4, ShardStrategy::Hash);
        map.assign_node(0, 1, true);
        map.assign_node(0, 2, false);
        assert_eq!(map.shards[0].primary_node, 1);
        assert_eq!(map.shards[0].replica_nodes, vec![2]);
    }

    #[test]
    fn test_shard_map_rebalance_primary() {
        let mut map = ShardMap::new("users", 4, ShardStrategy::Hash);
        map.assign_node(0, 1, true);
        map.assign_node(0, 2, false);
        map.rebalance_primary(0, 2);
        assert_eq!(map.shards[0].primary_node, 2);
        assert!(map.shards[0].replica_nodes.contains(&1));
    }

    #[test]
    fn test_consistent_hash_basic() {
        let nodes = vec![1, 2, 3];
        let ch = ConsistentHash::build(&nodes, 256);
        assert_eq!(ch.ring_len(), 768);

        for i in 0..100 {
            let key = format!("key_{}", i);
            let node = ch.route(&key);
            assert!(node.is_some());
            assert!(nodes.contains(&node.unwrap()));
        }
    }

    #[test]
    fn test_consistent_hash_add_remove() {
        let nodes = vec![1, 2];
        let mut ch = ConsistentHash::build(&nodes, 256);
        let initial_len = ch.ring_len();

        ch.add_node(3);
        assert_eq!(ch.ring_len(), initial_len + 256);

        ch.remove_node(1);
        assert_eq!(ch.ring_len(), 512);
    }

    #[test]
    fn test_router_route() {
        let mut router = Router::new();
        let mut map = ShardMap::new("users", 16, ShardStrategy::Hash);
        for i in 0..16u32 {
            map.assign_node(i, (i % 4 + 1) as u64, true);
        }
        router.install_shard_map(map);

        let route = router.route("users", "user_12345").unwrap();
        assert_eq!(route.shard_map_version, 1);
        assert!(route.target_node >= 1 && route.target_node <= 4);
    }

    #[test]
    fn test_router_unknown_table() {
        let router = Router::new();
        let result = router.route("nonexistent", "key");
        assert!(matches!(result, Err(RouteError::NoShardMap(_))));
    }

    #[test]
    fn test_router_stale_version() {
        let mut router = Router::new();
        let mut map = ShardMap::new("users", 4, ShardStrategy::Hash);
        map.assign_node(0, 1, true);
        router.install_shard_map(map);

        assert!(router.handle_stale_version("users", 5));
        assert!(!router.handle_stale_version("users", 1));
    }

    #[test]
    fn test_router_fallback() {
        let mut router = Router::new();
        let mut map = ShardMap::new("users", 4, ShardStrategy::Hash);
        map.assign_node(0, 1, true);
        map.assign_node(0, 2, false);
        map.assign_node(0, 3, false);
        router.install_shard_map(map);

        let route = router.on_node_unavailable("users", 0, 1).unwrap();
        assert_eq!(route.target_node, 2);
        assert_eq!(route.replica_fallback, vec![3]);
    }

    #[test]
    fn test_hash_key_deterministic() {
        let h1 = hash_key("hello");
        let h2 = hash_key("hello");
        assert_eq!(h1, h2);

        let h3 = hash_key("world");
        assert_ne!(h1, h3);
    }

    #[test]
    fn test_hash_key_to_shard() {
        let shard = hash_key_to_shard("test_key", 8);
        assert!(shard < 8);
    }

    #[test]
    fn test_rebalancer_lifecycle() {
        let mut rb = Rebalancer::new();
        rb.start_rebalance(0, "users", 1, 2);
        assert!(rb.is_rebalancing(0));

        assert_eq!(rb.advance_phase(0), Some(RebalancePhase::IncrementalCatchup));
        assert_eq!(rb.advance_phase(0), Some(RebalancePhase::DrainAndSwitch));
        assert_eq!(rb.advance_phase(0), Some(RebalancePhase::Complete));

        let state = rb.complete_rebalance(0);
        assert!(state.is_some());
        assert!(!rb.is_rebalancing(0));
    }

    #[test]
    fn test_shard_all_nodes() {
        let mut map = ShardMap::new("t", 1, ShardStrategy::Hash);
        map.assign_node(0, 1, true);
        map.assign_node(0, 2, false);
        map.assign_node(0, 3, false);

        let nodes = map.shards[0].all_nodes();
        assert_eq!(nodes, vec![1, 2, 3]);
    }

    #[test]
    fn test_route_shard_direct() {
        let mut router = Router::new();
        let mut map = ShardMap::new("users", 4, ShardStrategy::Hash);
        map.assign_node(2, 5, true);
        router.install_shard_map(map);

        let route = router.route_shard("users", 2).unwrap();
        assert_eq!(route.target_node, 5);
    }
}
