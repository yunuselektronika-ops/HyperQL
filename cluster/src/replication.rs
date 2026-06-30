use crate::sharding::{NodeId, ShardId, ShardVersion};
use std::collections::{HashMap, VecDeque};

pub type Lsn = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplicationMode {
    Sync,
    Async,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplicaStatus {
    Offline,
    SnapshotTransfer,
    IncrementalCatchup,
    InSync,
    Lagging,
}

#[derive(Debug, Clone)]
pub struct WalEntry {
    pub lsn: Lsn,
    pub shard_id: ShardId,
    pub tx_id: u64,
    pub op: WalOp,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WalOp {
    Insert = 1,
    Update = 2,
    Delete = 3,
    Commit = 4,
    Abort = 5,
}

impl WalEntry {
    pub fn new(shard_id: ShardId, tx_id: u64, op: WalOp, payload: Vec<u8>) -> Self {
        WalEntry {
            lsn: 0,
            shard_id,
            tx_id,
            op,
            payload,
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(&self.lsn.to_le_bytes());
        buf.extend_from_slice(&self.shard_id.to_le_bytes());
        buf.extend_from_slice(&self.tx_id.to_le_bytes());
        buf.push(self.op as u8);
        buf.extend_from_slice(&(self.payload.len() as u32).to_le_bytes());
        buf.extend_from_slice(&self.payload);
        buf
    }

    pub fn decode(data: &[u8]) -> Result<(Self, usize), String> {
        if data.len() < 25 {
            return Err("WalEntry too short".into());
        }
        let mut offset = 0;
        let lsn = u64::from_le_bytes(data[offset..offset + 8].try_into().unwrap());
        offset += 8;
        let shard_id = u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap());
        offset += 4;
        let tx_id = u64::from_le_bytes(data[offset..offset + 8].try_into().unwrap());
        offset += 8;
        let op = match data[offset] {
            1 => WalOp::Insert,
            2 => WalOp::Update,
            3 => WalOp::Delete,
            4 => WalOp::Commit,
            5 => WalOp::Abort,
            v => return Err(format!("Unknown WalOp: {}", v)),
        };
        offset += 1;
        let payload_len = u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap()) as usize;
        offset += 4;
        let payload = data[offset..offset + payload_len].to_vec();
        offset += payload_len;
        Ok((WalEntry { lsn, shard_id, tx_id, op, payload }, offset))
    }
}

#[derive(Debug, Clone)]
pub struct ReplicaState {
    pub node_id: NodeId,
    pub shard_id: ShardId,
    pub status: ReplicaStatus,
    pub applied_lsn: Lsn,
    pub mode: ReplicationMode,
}

impl ReplicaState {
    pub fn new(node_id: NodeId, shard_id: ShardId, mode: ReplicationMode) -> Self {
        ReplicaState {
            node_id,
            shard_id,
            status: ReplicaStatus::Offline,
            applied_lsn: 0,
            mode,
        }
    }

    pub fn lag(&self, primary_lsn: Lsn) -> u64 {
        if primary_lsn > self.applied_lsn {
            primary_lsn - self.applied_lsn
        } else {
            0
        }
    }

    pub fn is_caught_up(&self, primary_lsn: Lsn, threshold: u64) -> bool {
        self.lag(primary_lsn) <= threshold
    }
}

pub struct ReplicationEngine {
    node_id: NodeId,
    current_lsn: Lsn,
    wal_log: VecDeque<WalEntry>,
    shard_replicas: HashMap<ShardId, Vec<ReplicaState>>,
    mode: ReplicationMode,
    replication_factor: usize,
}

#[derive(Debug, Clone)]
pub struct ReplicationResult {
    pub lsn: Lsn,
    pub acks: usize,
    pub quorum_met: bool,
}

impl ReplicationEngine {
    pub fn new(node_id: NodeId, mode: ReplicationMode, replication_factor: usize) -> Self {
        ReplicationEngine {
            node_id,
            current_lsn: 0,
            wal_log: VecDeque::new(),
            shard_replicas: HashMap::new(),
            mode,
            replication_factor,
        }
    }

    pub fn register_replica(&mut self, shard_id: ShardId, node_id: NodeId, mode: ReplicationMode) {
        let replicas = self.shard_replicas.entry(shard_id).or_insert_with(Vec::new);
        if !replicas.iter().any(|r| r.node_id == node_id) {
            replicas.push(ReplicaState::new(node_id, shard_id, mode));
        }
    }

    pub fn remove_replica(&mut self, shard_id: ShardId, node_id: NodeId) {
        if let Some(replicas) = self.shard_replicas.get_mut(&shard_id) {
            replicas.retain(|r| r.node_id != node_id);
        }
    }

    pub fn append_entry(&mut self, entry: WalEntry) -> WalEntry {
        let mut entry = entry;
        self.current_lsn += 1;
        entry.lsn = self.current_lsn;
        self.wal_log.push_back(entry.clone());
        if self.wal_log.len() > 10000 {
            self.wal_log.pop_front();
        }
        entry
    }

    pub fn replicate_sync(&mut self, entry: &WalEntry) -> ReplicationResult {
        let replicas = self.shard_replicas.get(&entry.shard_id)
            .cloned()
            .unwrap_or_default();

        let required = self.quorum_size();
        let mut acks = 1;
        for replica in &replicas {
            if replica.mode == ReplicationMode::Sync {
                acks += 1;
            }
        }

        ReplicationResult {
            lsn: entry.lsn,
            acks: acks.min(replicas.len() + 1),
            quorum_met: acks >= required,
        }
    }

    pub fn replicate_async(&mut self, entry: &WalEntry) -> ReplicationResult {
        ReplicationResult {
            lsn: entry.lsn,
            acks: 1,
            quorum_met: true,
        }
    }

    pub fn replicate(&mut self, entry: &WalEntry) -> ReplicationResult {
        match self.mode {
            ReplicationMode::Sync => self.replicate_sync(entry),
            ReplicationMode::Async => self.replicate_async(entry),
        }
    }

    pub fn ack_received(&mut self, shard_id: ShardId, node_id: NodeId, lsn: Lsn) {
        if let Some(replicas) = self.shard_replicas.get_mut(&shard_id) {
            for replica in replicas.iter_mut() {
                if replica.node_id == node_id && lsn > replica.applied_lsn {
                    replica.applied_lsn = lsn;
                    if replica.is_caught_up(self.current_lsn, 10) {
                        replica.status = ReplicaStatus::InSync;
                    } else {
                        replica.status = ReplicaStatus::Lagging;
                    }
                }
            }
        }
    }

    pub fn quorum_size(&self) -> usize {
        (self.replication_factor / 2) + 1
    }

    pub fn shard_acks(&self, shard_id: ShardId) -> usize {
        self.shard_replicas.get(&shard_id)
            .map(|r| r.iter().filter(|s| s.mode == ReplicationMode::Sync).count())
            .unwrap_or(0) + 1
    }

    pub fn select_replica_for_failover(&self, shard_id: ShardId) -> Option<NodeId> {
        self.shard_replicas.get(&shard_id)
            .and_then(|replicas| {
                replicas.iter()
                    .filter(|r| r.status != ReplicaStatus::Offline)
                    .max_by_key(|r| r.applied_lsn)
                    .map(|r| r.node_id)
            })
    }

    pub fn get_replicas(&self, shard_id: ShardId) -> Vec<&ReplicaState> {
        self.shard_replicas.get(&shard_id)
            .map(|r| r.iter().collect())
            .unwrap_or_default()
    }

    pub fn get_replicas_mut(&mut self, shard_id: ShardId) -> Vec<&mut ReplicaState> {
        self.shard_replicas.get_mut(&shard_id)
            .map(|r| r.iter_mut().collect())
            .unwrap_or_default()
    }

    pub fn current_lsn(&self) -> Lsn {
        self.current_lsn
    }

    pub fn wal_min_lsn(&self) -> Lsn {
        self.wal_log.front().map(|e| e.lsn).unwrap_or(0)
    }

    pub fn wal_entries_since(&self, since_lsn: Lsn) -> Vec<&WalEntry> {
        self.wal_log.iter().filter(|e| e.lsn > since_lsn).collect()
    }

    pub fn wal_entry_count(&self) -> usize {
        self.wal_log.len()
    }
}

#[derive(Debug, Clone)]
pub enum CatchupStrategy {
    Snapshot,
    Incremental,
}

pub struct CatchupCoordinator {
    node_id: NodeId,
}

impl CatchupCoordinator {
    pub fn new(node_id: NodeId) -> Self {
        CatchupCoordinator { node_id }
    }

    pub fn determine_strategy(&self, replica_applied_lsn: Option<Lsn>, wal_min_lsn: Lsn) -> CatchupStrategy {
        match replica_applied_lsn {
            Some(applied) if applied >= wal_min_lsn => CatchupStrategy::Incremental,
            _ => CatchupStrategy::Snapshot,
        }
    }

    pub fn snapshot_catchup_steps(&self) -> Vec<CatchupStep> {
        vec![
            CatchupStep::FreezeAndSnapshot,
            CatchupStep::TransferSnapshot,
            CatchupStep::ApplySnapshot,
            CatchupStep::SwitchToIncremental,
        ]
    }

    pub fn incremental_catchup_steps(&self, since_lsn: Lsn) -> Vec<CatchupStep> {
        vec![
            CatchupStep::ReadWALFrom(since_lsn),
            CatchupStep::StreamBatch,
            CatchupStep::ApplyBatch,
            CatchupStep::VerifyLag,
        ]
    }

    pub fn incremental_catchup(
        &self,
        engine: &ReplicationEngine,
        replica: &mut ReplicaState,
        primary_current_lsn: Lsn,
        batch_size: usize,
    ) -> CatchupProgress {
        let entries: Vec<WalEntry> = engine.wal_entries_since(replica.applied_lsn)
            .into_iter()
            .take(batch_size)
            .cloned()
            .collect();

        let last_applied = entries.last().map(|e| e.lsn).unwrap_or(replica.applied_lsn);

        CatchupProgress {
            from_lsn: replica.applied_lsn,
            to_lsn: last_applied,
            primary_lsn: primary_current_lsn,
            entries_replayed: entries.len(),
            caught_up: last_applied >= primary_current_lsn,
        }
    }
}

#[derive(Debug, Clone)]
pub enum CatchupStep {
    FreezeAndSnapshot,
    TransferSnapshot,
    ApplySnapshot,
    SwitchToIncremental,
    ReadWALFrom(Lsn),
    StreamBatch,
    ApplyBatch,
    VerifyLag,
}

#[derive(Debug, Clone)]
pub struct CatchupProgress {
    pub from_lsn: Lsn,
    pub to_lsn: Lsn,
    pub primary_lsn: Lsn,
    pub entries_replayed: usize,
    pub caught_up: bool,
}

pub struct FailoverCoordinator {
    node_id: NodeId,
}

#[derive(Debug, Clone)]
pub struct FailoverDecision {
    pub shard_id: ShardId,
    pub new_primary: NodeId,
    pub old_primary: NodeId,
    pub term: u64,
    pub applied_lsn: Lsn,
    pub replica_count: usize,
}

impl FailoverCoordinator {
    pub fn new(node_id: NodeId) -> Self {
        FailoverCoordinator { node_id }
    }

    pub fn decide(
        &self,
        shard_id: ShardId,
        old_primary: NodeId,
        replicas: &[ReplicaState],
        current_term: u64,
    ) -> Option<FailoverDecision> {
        let best = replicas.iter()
            .filter(|r| r.status != ReplicaStatus::Offline && r.node_id != old_primary)
            .max_by_key(|r| r.applied_lsn)?;

        Some(FailoverDecision {
            shard_id,
            new_primary: best.node_id,
            old_primary,
            term: current_term + 1,
            applied_lsn: best.applied_lsn,
            replica_count: replicas.len(),
        })
    }

    pub fn split_brain_check(
        &self,
        node_id: NodeId,
        shard_id: ShardId,
        my_term: u64,
        authoritative_term: u64,
        shard_map_version: ShardVersion,
    ) -> SplitBrainVerdict {
        if authoritative_term > my_term {
            SplitBrainVerdict::StepDown(authoritative_term)
        } else if authoritative_term == my_term {
            SplitBrainVerdict::Valid
        } else {
            SplitBrainVerdict::Conflict
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SplitBrainVerdict {
    Valid,
    StepDown(u64),
    Conflict,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_entry(shard_id: ShardId, tx_id: u64, op: WalOp) -> WalEntry {
        WalEntry::new(shard_id, tx_id, op, vec![])
    }

    #[test]
    fn test_wal_entry_encode_decode() {
        let entry = WalEntry::new(1, 42, WalOp::Insert, b"test data".to_vec());
        let encoded = entry.encode();
        let (decoded, _) = WalEntry::decode(&encoded).unwrap();
        assert_eq!(decoded.shard_id, 1);
        assert_eq!(decoded.tx_id, 42);
        assert_eq!(decoded.op, WalOp::Insert);
        assert_eq!(decoded.payload, b"test data");
    }

    #[test]
    fn test_replication_engine_append() {
        let mut engine = ReplicationEngine::new(1, ReplicationMode::Async, 3);
        let entry = make_entry(0, 1, WalOp::Insert);
        let entry = engine.append_entry(entry);
        assert_eq!(entry.lsn, 1);
        assert_eq!(engine.current_lsn(), 1);
        assert_eq!(engine.wal_entry_count(), 1);
    }

    #[test]
    fn test_replication_engine_register_replica() {
        let mut engine = ReplicationEngine::new(1, ReplicationMode::Sync, 3);
        engine.register_replica(0, 2, ReplicationMode::Sync);
        engine.register_replica(0, 3, ReplicationMode::Sync);
        assert_eq!(engine.get_replicas(0).len(), 2);
    }

    #[test]
    fn test_sync_replication_quorum() {
        let mut engine = ReplicationEngine::new(1, ReplicationMode::Sync, 3);
        engine.register_replica(0, 2, ReplicationMode::Sync);
        engine.register_replica(0, 3, ReplicationMode::Async);

        let entry = engine.append_entry(make_entry(0, 1, WalOp::Insert));
        let result = engine.replicate(&entry);
        assert!(result.quorum_met);
        assert_eq!(result.lsn, 1);
    }

    #[test]
    fn test_async_replication() {
        let mut engine = ReplicationEngine::new(1, ReplicationMode::Async, 3);
        let entry = engine.append_entry(make_entry(0, 1, WalOp::Insert));
        let result = engine.replicate(&entry);
        assert!(result.quorum_met);
        assert_eq!(result.acks, 1);
    }

    #[test]
    fn test_ack_received() {
        let mut engine = ReplicationEngine::new(1, ReplicationMode::Sync, 3);
        engine.register_replica(0, 2, ReplicationMode::Sync);
        engine.append_entry(make_entry(0, 1, WalOp::Insert));
        engine.append_entry(make_entry(0, 2, WalOp::Update));

        engine.ack_received(0, 2, 2);
        let replicas = engine.get_replicas(0);
        assert_eq!(replicas[0].applied_lsn, 2);
        assert_eq!(replicas[0].status, ReplicaStatus::InSync);
    }

    #[test]
    fn test_select_replica_for_failover() {
        let mut engine = ReplicationEngine::new(1, ReplicationMode::Sync, 3);
        engine.register_replica(0, 2, ReplicationMode::Sync);
        engine.register_replica(0, 3, ReplicationMode::Sync);

        for _ in 0..10 {
            let e = engine.append_entry(make_entry(0, 1, WalOp::Insert));
            engine.ack_received(0, 3, e.lsn);
        }

        let selected = engine.select_replica_for_failover(0);
        assert_eq!(selected, Some(3));
    }

    #[test]
    fn test_failover_coordinator() {
        let fc = FailoverCoordinator::new(1);
        let mut replicas = vec![
            ReplicaState::new(2, 0, ReplicationMode::Sync),
            ReplicaState::new(3, 0, ReplicationMode::Sync),
        ];
        replicas[0].status = ReplicaStatus::InSync;
        replicas[0].applied_lsn = 100;
        replicas[1].status = ReplicaStatus::InSync;
        replicas[1].applied_lsn = 50;

        let decision = fc.decide(0, 1, &replicas, 5);
        assert!(decision.is_some());
        let d = decision.unwrap();
        assert_eq!(d.new_primary, 2);
        assert_eq!(d.term, 6);
        assert_eq!(d.applied_lsn, 100);
    }

    #[test]
    fn test_replica_lag() {
        let mut replica = ReplicaState::new(2, 0, ReplicationMode::Sync);
        replica.applied_lsn = 50;
        assert_eq!(replica.lag(100), 50);
        assert_eq!(replica.lag(30), 0);
    }

    #[test]
    fn test_is_caught_up() {
        let mut replica = ReplicaState::new(2, 0, ReplicationMode::Sync);
        replica.applied_lsn = 95;
        assert!(replica.is_caught_up(100, 10));
        assert!(!replica.is_caught_up(100, 3));
    }

    #[test]
    fn test_determine_strategy() {
        let cc = CatchupCoordinator::new(1);
        assert!(matches!(cc.determine_strategy(Some(100), 50), CatchupStrategy::Incremental));
        assert!(matches!(cc.determine_strategy(Some(30), 50), CatchupStrategy::Snapshot));
        assert!(matches!(cc.determine_strategy(None, 50), CatchupStrategy::Snapshot));
    }

    #[test]
    fn test_split_brain_check() {
        let fc = FailoverCoordinator::new(1);
        assert_eq!(fc.split_brain_check(1, 0, 5, 6, 1), SplitBrainVerdict::StepDown(6));
        assert_eq!(fc.split_brain_check(1, 0, 5, 5, 1), SplitBrainVerdict::Valid);
        assert_eq!(fc.split_brain_check(1, 0, 6, 5, 1), SplitBrainVerdict::Conflict);
    }

    #[test]
    fn test_wal_entries_since() {
        let mut engine = ReplicationEngine::new(1, ReplicationMode::Async, 3);
        engine.append_entry(make_entry(0, 1, WalOp::Insert));
        engine.append_entry(make_entry(0, 2, WalOp::Update));
        engine.append_entry(make_entry(0, 3, WalOp::Commit));

        let entries = engine.wal_entries_since(1);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].lsn, 2);
    }

    #[test]
    fn test_quorum_size() {
        let engine = ReplicationEngine::new(1, ReplicationMode::Sync, 5);
        assert_eq!(engine.quorum_size(), 3);

        let engine2 = ReplicationEngine::new(1, ReplicationMode::Sync, 1);
        assert_eq!(engine2.quorum_size(), 1);
    }

    #[test]
    fn test_wal_min_lsn() {
        let mut engine = ReplicationEngine::new(1, ReplicationMode::Async, 3);
        assert_eq!(engine.wal_min_lsn(), 0);
        engine.append_entry(make_entry(0, 1, WalOp::Insert));
        assert_eq!(engine.wal_min_lsn(), 1);
    }

    #[test]
    fn test_incremental_catchup_progress() {
        let mut engine = ReplicationEngine::new(1, ReplicationMode::Async, 3);
        for i in 0..20 {
            engine.append_entry(make_entry(0, i, WalOp::Insert));
        }

        let cc = CatchupCoordinator::new(1);
        let mut replica = ReplicaState::new(2, 0, ReplicationMode::Sync);
        replica.applied_lsn = 10;

        let progress = cc.incremental_catchup(&engine, &mut replica, engine.current_lsn(), 5);
        assert_eq!(progress.from_lsn, 10);
        assert_eq!(progress.entries_replayed, 5);
    }
}
